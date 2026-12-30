#!/usr/bin/perl
# Keeps the local Anvil chain across a hard stop of Docker.
#
# Anvil keeps the chain in memory. Its --state file is rewritten in place on a timer, so a
# hard stop can lose recent blocks or leave a half-written file. This wrapper runs Anvil on
# a private port, publishes RPC only after the chain snapshot is safely replaced, and
# reloads that snapshot on startup. Pending transactions are journaled separately because
# the snapshot does not include the mempool.
use strict;
use warnings;
use JSON::PP;
use Compress::Zlib qw(memGunzip);
use IO::Socket::INET;
use IO::Select;
use File::Path qw(make_path);
use Time::HiRes qw(time sleep);

$| = 1;

my $DIR = $ENV{EVM_STATE_DIR} || "/state";
my $PUBLIC = 8545;
my $PRIVATE = 8546;
my $BLOCK_TIME = 2;
my $HISTORY = 1024;
my $CUSHION = 16;

my $JSON = JSON::PP->new->canonical->allow_nonref;
my $SNAP = "$DIR/chain.json.gz";
my $PENDING = "$DIR/chain.pending";
my $LEGACY = "$DIR/anvil.json";

my $anvil_pid;
my $height = 0;
my $stopping = 0;

sub logmsg { print "durable-evm: @_\n" }

sub halt {
    logmsg("ERROR: @_");
    logmsg("not serving RPC. The previous files are kept in $DIR.");
    sleep 5 while !$stopping;
    exit 1;
}

sub rpc {
    my ($method, @params) = @_;
    my $body = $JSON->encode({ jsonrpc => "2.0", id => 1, method => $method, params => \@params });
    my $sock = IO::Socket::INET->new(PeerAddr => "127.0.0.1:$PRIVATE", Proto => "tcp", Timeout => 60)
        or die "anvil unreachable: $!";
    my $req = "POST / HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: "
        . length($body) . "\r\nConnection: close\r\n\r\n$body";
    print $sock $req;
    local $/;
    my $raw = <$sock>;
    close $sock;
    die "empty anvil response for $method" unless defined $raw && $raw =~ /\r\n\r\n(.*)\z/s;
    my $msg = $JSON->decode($1);
    die "$method: $msg->{error}{message}" if $msg->{error};
    return $msg->{result};
}

sub hexnum { hex($_[0]) }

sub tip {
    my $block = rpc("eth_getBlockByNumber", "latest", JSON::PP::false);
    return (hexnum($block->{number}), $block->{hash}, hexnum($block->{timestamp}));
}

sub write_atomic {
    my ($path, $bytes) = @_;
    my $tmp = "$path.tmp";
    open my $fh, ">", $tmp or die "write $tmp: $!";
    binmode $fh;
    print $fh $bytes;
    $fh->sync or die "sync $tmp: $!";
    close $fh;
    rename $tmp, $path or die "rename $path: $!";
}

sub raw_of {
    my ($hash) = @_;
    my $raw = rpc("eth_getRawTransactionByHash", $hash);
    die "missing raw transaction $hash" unless defined $raw;
    return $raw;
}

sub pending_raws {
    my $pool = rpc("txpool_content");
    my @raw;
    for my $group (qw(pending queued)) {
        my $by_sender = $pool->{$group} || {};
        for my $sender (sort keys %$by_sender) {
            for my $nonce (sort { hexnum($a) <=> hexnum($b) } keys %{ $by_sender->{$sender} }) {
                push @raw, raw_of($by_sender->{$sender}{$nonce}{hash});
            }
        }
    }
    return @raw;
}

sub save_pending {
    write_atomic($PENDING, join("", map { "$_\n" } pending_raws()));
}

sub snapshot {
    my $hex = rpc("anvil_dumpState");
    $hex =~ s/\A0x//;
    write_atomic($SNAP, pack("H*", $hex));
    save_pending();
    my (undef, $hash) = tip();
    logmsg("snapshot at height $height $hash") if $ENV{EVM_SNAPSHOT_LOG};
}

sub load_file {
    my ($path) = @_;
    return undef unless defined $path && -f $path && -s $path;
    return $path if $path eq $LEGACY;
    open my $fh, "<", $path or die $!;
    binmode $fh;
    local $/;
    my $gz = <$fh>;
    close $fh;
    my $json = memGunzip($gz);
    halt("snapshot $path is unreadable") unless defined $json && length $json;
    my $out = "/tmp/chain-load.json";
    open my $w, ">", $out or die $!;
    binmode $w;
    print $w $json;
    close $w;
    return $out;
}

sub start_anvil {
    my ($load) = @_;
    my @cmd = (
        "anvil", "--host", "127.0.0.1", "--port", $PRIVATE, "--chain-id", "31337",
        "--no-mining", "--prune-history", $HISTORY, "--quiet",
    );
    push @cmd, "--load-state", $load if $load;
    push @cmd, "--timestamp", int(time()) unless $load;
    $anvil_pid = fork();
    die "fork: $!" unless defined $anvil_pid;
    if ($anvil_pid == 0) {
        exec @cmd or die "exec anvil: $!";
    }
    for (1 .. 300) {
        my $ok = eval { rpc("eth_chainId"); 1 };
        return if $ok;
        halt("anvil exited during startup") if waitpid($anvil_pid, 1) == $anvil_pid;
        sleep 0.2;
    }
    halt("anvil did not start");
}

sub stop_anvil {
    return unless $anvil_pid;
    kill "TERM", $anvil_pid;
    waitpid $anvil_pid, 0;
    $anvil_pid = undef;
}

sub restore_pending {
    return unless -f $PENDING;
    open my $fh, "<", $PENDING or die $!;
    while (my $raw = <$fh>) {
        chomp $raw;
        next unless $raw =~ /\A0x[0-9a-fA-F]+\z/;
        eval { rpc("eth_sendRawTransaction", $raw) };
    }
    close $fh;
}

sub mine_one {
    my (undef, undef, $parent_ts) = tip();
    my $ts = int(time());
    $ts = $parent_ts + 1 if $ts <= $parent_ts;
    rpc("evm_mine", sprintf("0x%x", $ts));
    ($height) = tip();
    snapshot();
}

sub read_http {
    my ($sock) = @_;
    my $data = "";
    while ($data !~ /\r\n\r\n/) {
        my $n = sysread($sock, my $buf, 4096);
        return undef unless $n;
        $data .= $buf;
        return undef if length($data) > 2_000_000;
    }
    my ($head, $rest) = split /\r\n\r\n/, $data, 2;
    my ($len) = $head =~ /Content-Length:\s*(\d+)/i;
    $len ||= 0;
    while (length($rest) < $len) {
        my $n = sysread($sock, my $buf, $len - length($rest));
        return undef unless $n;
        $rest .= $buf;
    }
    return substr($rest, 0, $len);
}

sub is_write {
    my ($method) = @_;
    return 0 unless defined $method;
    return 0 if $method =~ /\A(eth_get|eth_blockNumber|eth_chainId|eth_call|eth_estimateGas|eth_gasPrice|eth_feeHistory|eth_maxPriorityFeePerGas|eth_accounts|eth_syncing|eth_coinbase|eth_mining|net_|web3_|txpool_|anvil_nodeInfo|anvil_getAutomine|rpc_)/;
    return 1;
}

sub methods_of {
    my ($body) = @_;
    my $msg = eval { $JSON->decode($body) };
    return () unless $msg;
    my @calls = ref $msg eq "ARRAY" ? @$msg : ($msg);
    return map { $_->{method} } grep { ref $_ eq "HASH" } @calls;
}

sub serve {
    my $server = IO::Socket::INET->new(
        LocalAddr => "0.0.0.0:$PUBLIC", Proto => "tcp", Listen => 64, ReuseAddr => 1,
    ) or die "listen: $!";
    $server->blocking(0);
    my $sel = IO::Select->new($server);
    my $next_mine = time() + $BLOCK_TIME;
    logmsg("serving at height $height");
    while (!$stopping) {
        my $timeout = $next_mine - time();
        $timeout = 0 if $timeout < 0;
        for my $sock ($sel->can_read($timeout)) {
            next unless $sock == $server;
            my $client = $server->accept or next;
            $client->blocking(1);
            my $body = read_http($client);
            if (defined $body) {
                my $write = grep { is_write($_) } methods_of($body);
                my $up = IO::Socket::INET->new(PeerAddr => "127.0.0.1:$PRIVATE", Proto => "tcp", Timeout => 60);
                if ($up) {
                    my $req = "POST / HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: "
                        . length($body) . "\r\nConnection: close\r\n\r\n$body";
                    print $up $req;
                    local $/;
                    my $raw = <$up>;
                    close $up;
                    my $saved = 1;
                    if ($write) {
                        $saved = eval { ($height) = tip(); snapshot(); 1 };
                        logmsg("persist failed: $@") unless $saved;
                    }
                    if (!$saved) {
                        my $err = $JSON->encode({ jsonrpc => "2.0", id => undef, error => { code => -32000, message => "chain state was not saved" } });
                        print $client "HTTP/1.1 500 Internal Server Error\r\nContent-Type: application/json\r\nContent-Length: " . length($err) . "\r\nConnection: close\r\n\r\n$err";
                    } elsif (defined $raw) {
                        print $client $raw;
                    }
                }
            }
            close $client;
        }
        if (time() >= $next_mine) {
            my $ok = eval { mine_one(); 1 };
            if (!$ok) {
                logmsg("mine failed: $@");
                $stopping = 1;
            }
            $next_mine = time() + $BLOCK_TIME;
        }
        if ($anvil_pid && waitpid($anvil_pid, 1) == $anvil_pid) {
            logmsg("anvil exited");
            $stopping = 1;
        }
    }
}

$SIG{TERM} = $SIG{INT} = sub { $stopping = 1 };

make_path($DIR);
my $load;
if (-f $SNAP && -s $SNAP) {
    $load = load_file($SNAP);
    logmsg("loading snapshot");
} elsif (-f $LEGACY && -s $LEGACY) {
    $load = $LEGACY;
    logmsg("loading existing anvil.json");
}

start_anvil($load);
rpc("evm_setAutomine", JSON::PP::false);
($height) = tip();
restore_pending();
snapshot();

# Historical balance reads need a short window of blocks mined after the reload.
for (1 .. $CUSHION) {
    mine_one();
}
logmsg("ready at height $height");
serve();

eval { snapshot() };
stop_anvil();
logmsg("stopped at height $height");
exit 0;
