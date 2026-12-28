"use client";

import { useEffect, useRef, useState } from "react";
import Link from "next/link";
import type {
  BankAccount,
  Deposit,
  DepositAddress,
  TransferPolicy,
  Withdrawal,
  WithdrawalPreview,
} from "@exchange/sdk";
import { Copy } from "lucide-react";
import { toast } from "sonner";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Input } from "@/components/ui/input";
import { useExchangeClient } from "@/lib/hooks/useExchangeClient";
import { useExchangeStore } from "@/lib/store";
import { isForeignParty } from "@/lib/labels";
import { testToolsEnabled } from "@/lib/faucet";
import { useT, useTf } from "@/lib/i18n";
import { useUiStore } from "@/lib/ui-store";
import {
  atomsToDecimal,
  compareAtoms,
  decimalToAtoms,
  formatAtoms,
  formatWhenTime,
  fractionDigits,
  shortenAddress,
} from "@/lib/money";
import {
  CANCELLABLE,
  VND,
  depositStatusLabel,
  errorCode,
  transferError,
  useTransfers,
  withdrawalStatusLabel,
  withdrawalSteps,
  type StepState,
} from "@/lib/transfers";
import { cn } from "@/lib/utils";
import { DepositQr } from "@/components/transfers/DepositQr";

export type TransferTab = "deposit" | "withdraw";
type Transfers = ReturnType<typeof useTransfers>;
type Problem = { sentence: string; code?: string };

/** Codes after which the withdraw button stays off for this asset until the dialog reopens. */
const BLOCKING = new Set(["RECON_HALT", "CUSTODY_DISABLED", "CUSTODY_INCOMPLETE", "FIAT_DISABLED", "FIAT_INCOMPLETE"]);

export function TransferDialog({
  token,
  initialTab,
  open,
  onOpenChange,
}: {
  token: string | null;
  initialTab: TransferTab;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const tf = useTf();
  const transfers = useTransfers(open);
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[85dvh] overflow-y-auto border-line bg-surface duration-150 sm:max-w-lg">
        <DialogHeader>
          <DialogTitle className="text-xl text-text">{token}</DialogTitle>
          <DialogDescription className="text-text-dim">
            {tf("transfer.dialogLead", { token: token ?? "" })}
          </DialogDescription>
        </DialogHeader>
        {token && (
          <TransferPanel key={`${token}:${initialTab}`} token={token} initialTab={initialTab} transfers={transfers} />
        )}
      </DialogContent>
    </Dialog>
  );
}

export function TransferPanel({
  token,
  initialTab = "deposit",
  transfers,
}: {
  token: string;
  initialTab?: TransferTab;
  transfers: Transfers;
}) {
  const t = useT();
  const isAuthenticated = useExchangeStore((state) => state.isAuthenticated);
  const accountStatus = useExchangeStore((state) => state.accountStatus);
  const kycGate = useExchangeStore((state) => state.kycGate);
  const [tab, setTab] = useState<TransferTab>(initialTab);

  if (!isAuthenticated) return <p className="text-sm text-text">{t("transfer.login")}</p>;
  if (kycGate === "ready" && accountStatus !== null && accountStatus !== "approved") {
    return (
      <p className="text-sm text-text">
        {t("transfer.kyc")}{" "}
        <Link href="/account" className="text-brand">
          {t("transfer.openProfile")}
        </Link>
      </p>
    );
  }

  return (
    <Tabs value={tab} onValueChange={(value) => setTab(value as TransferTab)}>
      <TabsList className="w-full border-b border-line">
        <TabsTrigger value="deposit">{t("wallet.deposit")}</TabsTrigger>
        <TabsTrigger value="withdraw">{t("wallet.withdraw")}</TabsTrigger>
      </TabsList>
      <TabsContent value="deposit" className="space-y-4 pt-3">
        {token === VND ? (
          <VndDeposit />
        ) : (
          <ChainDeposit token={token} deposits={transfers.deposits.filter((row) => row.token_ticker === token)} />
        )}
      </TabsContent>
      <TabsContent value="withdraw" className="space-y-4 pt-3">
        <WithdrawForm token={token} transfers={transfers} />
      </TabsContent>
    </Tabs>
  );
}

// ============================================================================
// Deposit
// ============================================================================

function ChainDeposit({ token, deposits }: { token: string; deposits: Deposit[] }) {
  const t = useT();
  const tf = useTf();
  const client = useExchangeClient();
  const decimals = useExchangeStore((state) => state.tokens[token]?.decimals ?? 0);
  const [address, setAddress] = useState<DepositAddress | null>(null);
  const [policy, setPolicy] = useState<TransferPolicy | null>(null);
  const [problem, setProblem] = useState<Problem | null>(null);

  useEffect(() => {
    let cancelled = false;
    client.rest
      .getTransferPolicy(token)
      .then((next) => {
        if (!cancelled) setPolicy(next);
      })
      .catch(() => undefined);
    client.rest
      .postDepositAddress({ token })
      .then((next) => {
        if (!cancelled) setAddress(next);
      })
      .catch((error: unknown) => {
        if (!cancelled) setProblem(transferError(error, t("transfer.issueFailed")));
      });
    return () => {
      cancelled = true;
    };
  }, [client, token, t]);

  const testCredit = testToolsEnabled && problem?.code === "CUSTODY_DISABLED";

  return (
    <>
      {problem ? (
        testCredit ? (
          <ClosedTransfer
            sentence={tf("transfer.depositClosed", { token })}
            hint={t("transfer.depositClosedHint")}
            code={problem.code}
          />
        ) : (
          <ProblemLine problem={problem} />
        )
      ) : !address ? (
        <p className="text-sm text-text-dim">{t("transfer.issuing")}</p>
      ) : (
        <div className="space-y-3">
          <p className="text-sm text-warn">{tf("transfer.onlyNetwork", { token })}</p>
          <DepositQr value={address.address} label={t("transfer.qr")} />
          <CopyField label={t("transfer.address")} value={address.address} />
          {address.memo && (
            <>
              <p className="text-sm text-warn">{t("transfer.memoRequired")}</p>
              <CopyField label={t("transfer.memo")} value={address.memo} />
            </>
          )}
        </div>
      )}

      {policy && (
        <dl className="grid grid-cols-[1fr_auto] gap-x-4 gap-y-1 text-sm">
          <dt className="text-text-dim">{t("transfer.confirmCredit")}</dt>
          <dd className="num">{policy.confirmations_credit}</dd>
          <dt className="text-text-dim">{t("transfer.confirmFinal")}</dt>
          <dd className="num">{policy.confirmations_final}</dd>
          <dt className="text-text-dim">{t("transfer.dust")}</dt>
          <dd className="num">
            {formatAtoms(policy.dust_atoms, decimals)} <span className="text-text-dim">{token}</span>
          </dd>
        </dl>
      )}

      <section>
        <h3 className="text-xs text-text-dim">{t("transfer.deposits")}</h3>
        {deposits.length === 0 ? (
          <p className="mt-2 text-sm text-text">{tf("transfer.noDeposits", { token })}</p>
        ) : (
          <ul className="mt-2 divide-y divide-line">
            {deposits.map((row) => (
              <li key={row.id}>
                <DepositRow row={row} decimals={decimals} creditAt={policy?.confirmations_credit ?? null} />
              </li>
            ))}
          </ul>
        )}
      </section>
    </>
  );
}

function ClosedTransfer({ sentence, hint, code }: { sentence: string; hint?: string; code?: string }) {
  return (
    <div className="space-y-2">
      <p className="text-sm text-text">
        {sentence} {code && <span className="text-text-dim">{code}</span>}
      </p>
      {hint && <p className="text-sm text-text-dim">{hint}</p>}
    </div>
  );
}

export function DepositRow({ row, decimals, creditAt }: { row: Deposit; decimals: number; creditAt: number | null }) {
  const t = useT();
  useUiStore((state) => state.locale);
  const needed = row.confirmations_credit ?? creditAt;
  const tone = row.status === "credited" ? "text-ok" : row.status === "reversed" ? "text-danger" : "text-warn";
  return (
    <div className="flex items-start justify-between gap-3 py-2 text-sm">
      <div className="min-w-0">
        <p className={tone}>
          {depositStatusLabel(row.status)} <span className="text-text-dim">{row.status}</span>
        </p>
        <p className="mt-0.5 truncate font-mono text-xs text-text-dim">
          {shortenAddress(row.tx_hash)} · {formatWhenTime(row.created_at)}
        </p>
      </div>
      <div className="shrink-0 text-right">
        <p className="num text-[13px]">
          {formatAtoms(row.amount, decimals)} <span className="text-text-dim">{row.token_ticker}</span>
        </p>
        <p className="num text-xs text-text-dim">
          {row.confirmations}
          {needed !== null ? `/${needed}` : ""} {t("transfer.confirmations")}
        </p>
      </div>
    </div>
  );
}

function VndDeposit() {
  const t = useT();
  const client = useExchangeClient();
  const foreign = isForeignParty(useExchangeStore((state) => state.partyKind));
  const [reference, setReference] = useState<{ code: string; account_number: string } | null>(null);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [accounts, setAccounts] = useState<BankAccount[] | null>(null);

  useEffect(() => {
    let cancelled = false;
    client.rest
      .getFiatReference()
      .then((next) => {
        if (!cancelled) setReference({ code: next.code, account_number: next.account_number });
      })
      .catch((error: unknown) => {
        if (!cancelled) setProblem(transferError(error, t("transfer.refFailed")));
      });
    client.rest
      .getBankAccounts()
      .then((next) => {
        if (!cancelled) setAccounts(next);
      })
      .catch(() => {
        if (!cancelled) setAccounts([]);
      });
    return () => {
      cancelled = true;
    };
  }, [client, t]);

  const dedicated = accounts?.find((row) => row.kind === "dedicated") ?? null;
  const linked = accounts?.filter((row) => row.kind === "linked") ?? [];

  if (problem) return <ProblemLine problem={problem} />;
  if (!reference) return <p className="text-sm text-text-dim">{t("transfer.readingRef")}</p>;

  return (
    <div className="space-y-3">
      <CopyField label={t("transfer.accountNumber")} value={reference.account_number} />
      <CopyField label={t("transfer.transferMemo")} value={reference.code} />
      <p className="text-sm text-text">{t("transfer.fiatMatch")}</p>
      {foreign ? (
        <p className="text-sm text-text">
          {t("transfer.foreignDedicated")}
          {dedicated ? <span className="num"> ••••{dedicated.last4}</span> : null}.
        </p>
      ) : accounts === null ? null : linked.length > 0 ? (
        <p className="text-sm text-text">
          {t("transfer.fromLinked")} <span className="num">{linked.map((row) => `••••${row.last4}`).join(", ")}</span>.
        </p>
      ) : (
        <p className="text-sm text-text">
          {t("transfer.noBank")}{" "}
          <Link href="/account" className="text-brand">
            {t("transfer.linkOnAccount")}
          </Link>
        </p>
      )}
    </div>
  );
}

// ============================================================================
// Withdraw
// ============================================================================

function WithdrawForm({ token, transfers }: { token: string; transfers: Transfers }) {
  const t = useT();
  const tf = useTf();
  const client = useExchangeClient();
  const fiat = token === VND;
  const decimals = useExchangeStore((state) => state.tokens[token]?.decimals ?? 0);
  const vndDecimals = useExchangeStore((state) => state.tokens[VND]?.decimals ?? 0);
  const available = useExchangeStore((state) => state.userBalances[token]?.available ?? "0");
  const foreign = isForeignParty(useExchangeStore((state) => state.partyKind));

  const [amountInput, setAmountInput] = useState("");
  const [destinationInput, setDestinationInput] = useState("");
  const [purpose, setPurpose] = useState("");
  const [fullName, setFullName] = useState("");
  const [beneficiaryAddress, setBeneficiaryAddress] = useState("");
  const [selectedAccountId, setSelectedAccountId] = useState("");
  const [policy, setPolicy] = useState<TransferPolicy | null>(null);
  const [accounts, setAccounts] = useState<BankAccount[] | null>(null);
  const [blocked, setBlocked] = useState<Problem | null>(null);
  const [preview, setPreview] = useState<{ key: string; result: WithdrawalPreview } | null>(null);
  const [previewProblem, setPreviewProblem] = useState<{ key: string; problem: Problem } | null>(null);
  const [submitProblem, setSubmitProblem] = useState<{ key: string; problem: Problem } | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const command = useRef<{ key: string; id: string } | null>(null);

  useEffect(() => {
    let cancelled = false;
    const block = (error: unknown) => {
      const code = errorCode(error);
      if (!cancelled && code && BLOCKING.has(code)) setBlocked(transferError(error));
    };
    if (fiat) {
      client.rest
        .getBankAccounts()
        .then((next) => {
          if (!cancelled) setAccounts(next);
        })
        .catch((error: unknown) => {
          if (!cancelled) setAccounts([]);
          block(error);
        });
    } else {
      client.rest
        .getTransferPolicy(token)
        .then((next) => {
          if (!cancelled) setPolicy(next);
        })
        .catch(block);
    }
    return () => {
      cancelled = true;
    };
  }, [client, token, fiat]);

  const amountText = amountInput.trim();
  const tooPrecise = amountText !== "" && fractionDigits(amountText) > decimals;
  const amountAtoms = amountText && !tooPrecise ? decimalToAtoms(amountText, decimals) : null;
  const overAvailable = amountAtoms !== null && compareAtoms(amountAtoms, available) > 0;
  const belowMinimum =
    amountAtoms !== null && policy !== null && compareAtoms(amountAtoms, policy.min_withdrawal_atoms) < 0;

  const dedicated = accounts?.find((row) => row.kind === "dedicated") ?? null;
  const linked = accounts?.filter((row) => row.kind === "linked") ?? [];
  const chosenAccount = fiat
    ? foreign
      ? dedicated
      : (linked.find((row) => row.id === selectedAccountId) ?? null)
    : null;
  const destination = fiat ? destinationInput.replace(/\D/g, "") : destinationInput.trim();
  const destinationOk = fiat
    ? chosenAccount !== null &&
      destination.length >= 6 &&
      destination.length <= 20 &&
      destination.endsWith(chosenAccount.last4)
    : destination.length > 0;
  const purposeText = purpose.trim();
  const purposeOk = !fiat || ([...purposeText].length >= 1 && [...purposeText].length <= 140);

  const previewKey = amountAtoms ? `${amountAtoms}|${destinationOk ? destination : ""}` : null;

  useEffect(() => {
    if (!previewKey || !amountAtoms) return;
    let cancelled = false;
    const timer = setTimeout(() => {
      client.rest
        .previewWithdrawal({ token, amount: amountAtoms, destination: destinationOk ? destination : undefined })
        .then((result) => {
          if (!cancelled) setPreview({ key: previewKey, result });
        })
        .catch((error: unknown) => {
          if (cancelled) return;
          const problem = transferError(error, t("transfer.previewFailed"));
          setPreviewProblem({ key: previewKey, problem });
          if (problem.code && BLOCKING.has(problem.code)) setBlocked(problem);
        });
    }, 300);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [client, token, previewKey, amountAtoms, destination, destinationOk, t]);

  const currentPreview = preview?.key === previewKey ? preview.result : null;
  const currentPreviewProblem = previewProblem?.key === previewKey ? previewProblem.problem : null;
  const needBeneficiary = currentPreview?.beneficiary_required === true;
  const beneficiaryOk = !needBeneficiary || (fullName.trim() !== "" && beneficiaryAddress.trim() !== "");
  const cold = currentPreview?.tier === "cold";

  const bodyKey = JSON.stringify([
    token,
    amountAtoms,
    destination,
    fiat ? purposeText : null,
    needBeneficiary ? [fullName.trim(), beneficiaryAddress.trim()] : null,
  ]);
  const currentSubmitProblem = submitProblem?.key === bodyKey ? submitProblem.problem : null;

  const reason: Problem | null = blocked
    ? blocked
    : !amountText
      ? { sentence: t("transfer.enterAmount") }
      : tooPrecise
        ? { sentence: tf("transfer.tooPrecise", { token, decimals }) }
        : !amountAtoms
          ? { sentence: t("transfer.invalidAmount") }
          : overAvailable
            ? { sentence: t("transfer.overAvailable") }
            : belowMinimum && policy
              ? {
                  sentence: tf("transfer.belowMin", {
                    amount: formatAtoms(policy.min_withdrawal_atoms, decimals),
                    token,
                  }),
                }
              : !destinationOk
                ? { sentence: destinationSentence(t, tf, fiat, foreign, accounts, chosenAccount) }
                : !purposeOk
                  ? { sentence: t("transfer.enterPurpose") }
                  : currentPreviewProblem
                    ? currentPreviewProblem
                    : !currentPreview
                      ? { sentence: t("transfer.previewing") }
                      : cold
                        ? { sentence: t("transfer.cold") }
                        : !beneficiaryOk
                          ? { sentence: t("transfer.enterBeneficiary") }
                          : currentSubmitProblem;
  const canSubmit =
    !submitting &&
    currentPreview !== null &&
    amountAtoms !== null &&
    (reason === null || reason === currentSubmitProblem);

  async function submit() {
    if (!canSubmit || !amountAtoms) return;
    if (command.current?.key !== bodyKey) command.current = { key: bodyKey, id: crypto.randomUUID() };
    setSubmitting(true);
    try {
      await client.rest.createWithdrawal({
        command_id: command.current.id,
        token,
        amount: amountAtoms,
        destination,
        purpose: fiat ? purposeText : null,
        beneficiary: needBeneficiary
          ? {
              full_name: fullName.trim(),
              address: beneficiaryAddress.trim(),
              ...(fiat ? { account_number: destination } : { wallet_address: destination }),
            }
          : null,
      });
      command.current = null;
      setAmountInput("");
      toast.success(t("transfer.withdrawSent"));
      void transfers.reload();
    } catch (error) {
      const problem = transferError(error, t("transfer.withdrawFailed"));
      if (problem.code && BLOCKING.has(problem.code)) setBlocked(problem);
      else setSubmitProblem({ key: bodyKey, problem });
      toast.error(problem.sentence);
    } finally {
      setSubmitting(false);
    }
  }

  const rows = transfers.withdrawals.filter((row) => row.token_ticker === token);

  return (
    <>
      {blocked?.code === "CUSTODY_DISABLED" ? (
        <ClosedTransfer sentence={tf("transfer.withdrawClosed", { token })} code={blocked.code} />
      ) : (
        <form
          className="space-y-3"
          onSubmit={(event) => {
            event.preventDefault();
            void submit();
          }}
        >
          <label className="block text-xs text-text-dim">
            <span className="flex items-center justify-between">
              <span>{t("transfer.amount")}</span>
              <button
                type="button"
                className="text-brand"
                onClick={() => setAmountInput(atomsToDecimal(available, decimals))}
              >
                {t("transfer.available")} <span className="num">{formatAtoms(available, decimals)}</span> {token}
              </button>
            </span>
            <Input
              className="num mt-1 text-right"
              inputMode="decimal"
              autoComplete="off"
              placeholder="0"
              value={amountInput}
              onChange={(event) => setAmountInput(event.target.value.replace(",", "."))}
            />
          </label>
          {policy && (
            <p className="text-xs text-text-dim">
              {t("transfer.minWithdraw")}{" "}
              <span className="num">{formatAtoms(policy.min_withdrawal_atoms, decimals)}</span> {token}.
            </p>
          )}

          {fiat ? (
            <>
              {foreign ? (
                <p className="text-sm text-text">
                  {dedicated ? (
                    <>
                      {t("transfer.withdrawToDedicated")} <span className="num">••••{dedicated.last4}</span>.
                    </>
                  ) : accounts === null ? (
                    t("transfer.readingDedicated")
                  ) : (
                    t("transfer.noDedicated")
                  )}
                </p>
              ) : (
                <label className="block text-xs text-text-dim">
                  {t("transfer.linkedAccount")}
                  <select
                    className="mt-1 h-9 w-full rounded-md border border-line bg-surface-2 px-2 text-sm text-text"
                    value={selectedAccountId}
                    onChange={(event) => setSelectedAccountId(event.target.value)}
                    disabled={linked.length === 0}
                  >
                    <option value="">{linked.length === 0 ? t("transfer.noLinked") : t("transfer.pickAccount")}</option>
                    {linked.map((row) => (
                      <option key={row.id} value={row.id}>
                        ••••{row.last4} · {row.bank_code}
                      </option>
                    ))}
                  </select>
                </label>
              )}
              {chosenAccount && (
                <label className="block text-xs text-text-dim">
                  {tf("transfer.enterAccount", { last4: chosenAccount.last4 })}
                  <Input
                    className="num mt-1"
                    inputMode="numeric"
                    autoComplete="off"
                    value={destinationInput}
                    onChange={(event) => setDestinationInput(event.target.value)}
                  />
                </label>
              )}
              <label className="block text-xs text-text-dim">
                {t("transfer.purpose")}
                <Input
                  className="mt-1"
                  maxLength={140}
                  value={purpose}
                  onChange={(event) => setPurpose(event.target.value)}
                />
              </label>
            </>
          ) : (
            <label className="block text-xs text-text-dim">
              {t("transfer.destination")}
              <Input
                className="mt-1 font-mono"
                autoComplete="off"
                spellCheck={false}
                value={destinationInput}
                onChange={(event) => setDestinationInput(event.target.value)}
              />
            </label>
          )}

          {needBeneficiary && (
            <div className="space-y-2 rounded-md border border-line p-3">
              <p className="text-xs text-text-dim">
                {t("transfer.beneficiary")}
                {currentPreview?.beneficiary_reason === "NO_VND_PRICE"
                  ? t("transfer.beneficiaryNoPrice")
                  : t("transfer.beneficiaryThreshold")}
              </p>
              <Input
                placeholder={t("transfer.fullName")}
                value={fullName}
                onChange={(event) => setFullName(event.target.value)}
              />
              <Input
                placeholder={t("transfer.homeAddress")}
                value={beneficiaryAddress}
                onChange={(event) => setBeneficiaryAddress(event.target.value)}
              />
              <p className="text-xs text-text-dim">
                {tf("transfer.beneficiaryDest", {
                  kind: fiat ? t("transfer.bankAccount") : t("transfer.walletAddress"),
                })}
              </p>
            </div>
          )}

          {currentPreview && (
            <div className="space-y-1 text-sm">
              {!fiat && currentPreview.gas_payer === "venue" && (
                <p className="text-text">{t("transfer.venuePaysGas")}</p>
              )}
              {currentPreview.tier === "warm" && <p className="text-warn">{t("transfer.warmWait")}</p>}
              {currentPreview.value_vnd && !fiat && (
                <p className="text-text-dim">
                  {t("transfer.markValue")}{" "}
                  <span className="num">{formatAtoms(currentPreview.value_vnd, vndDecimals)}</span> VND
                </p>
              )}
            </div>
          )}

          <button
            type="submit"
            disabled={!canSubmit}
            className="h-9 w-full rounded-md bg-surface-2 px-3 text-sm text-text transition-colors duration-150 disabled:opacity-50"
          >
            {submitting ? t("transfer.sending") : tf("transfer.withdrawToken", { token })}
          </button>
          {reason && (
            <p
              className={cn(
                "text-sm",
                reason === blocked || reason === currentSubmitProblem ? "text-danger" : "text-text-dim"
              )}
            >
              {reason.sentence} {reason.code && <span className="text-text-dim">{reason.code}</span>}
            </p>
          )}
        </form>
      )}

      <section>
        <h3 className="text-xs text-text-dim">{t("transfer.withdrawals")}</h3>
        {rows.length === 0 ? (
          <p className="mt-2 text-sm text-text">{tf("transfer.noWithdrawals", { token })}</p>
        ) : (
          <ul className="mt-2 divide-y divide-line">
            {rows.map((row) => (
              <li key={row.id}>
                <WithdrawalRow row={row} decimals={decimals} onChanged={transfers.reload} />
              </li>
            ))}
          </ul>
        )}
      </section>
    </>
  );
}

function destinationSentence(
  t: ReturnType<typeof useT>,
  tf: ReturnType<typeof useTf>,
  fiat: boolean,
  foreign: boolean,
  accounts: BankAccount[] | null,
  chosen: BankAccount | null
): string {
  if (!fiat) return t("transfer.enterDestination");
  if (accounts === null) return t("transfer.readingBanks");
  if (foreign && !chosen) return t("transfer.noDedicated");
  if (!foreign && !accounts.some((row) => row.kind === "linked")) {
    return t("transfer.linkBeforeWithdraw");
  }
  if (!chosen) return t("transfer.pickReceive");
  return tf("transfer.enterFullAccount", { last4: chosen.last4 });
}

export function WithdrawalRow({
  row,
  decimals,
  onChanged,
}: {
  row: Withdrawal;
  decimals: number;
  onChanged: () => Promise<void> | void;
}) {
  const t = useT();
  useUiStore((state) => state.locale);
  const client = useExchangeClient();
  const [cancelling, setCancelling] = useState(false);
  const fiat = row.token_ticker === VND;
  const steps = withdrawalSteps(row.status, fiat);
  const destination = fiat ? `••••${row.destination.replace(/\D/g, "").slice(-4)}` : shortenAddress(row.destination);

  const cancel = async () => {
    setCancelling(true);
    try {
      await client.rest.cancelWithdrawal(row.id);
      toast.success(t("transfer.cancelled"));
      await onChanged();
    } catch (error) {
      toast.error(transferError(error, t("transfer.cancelFailed")).sentence);
    } finally {
      setCancelling(false);
    }
  };

  return (
    <div className="space-y-2 py-2 text-sm">
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0">
          <p className="text-text">
            {withdrawalStatusLabel(row.status)} <span className="text-text-dim">{row.status}</span>
          </p>
          <p className="mt-0.5 truncate font-mono text-xs text-text-dim">
            {destination} · {formatWhenTime(row.created_at)}
            {row.tx_hash ? ` · ${shortenAddress(row.tx_hash)}` : ""}
          </p>
        </div>
        <p className="num shrink-0 text-[13px]">
          {formatAtoms(row.amount, decimals)} <span className="text-text-dim">{row.token_ticker}</span>
        </p>
      </div>
      <ol className="flex flex-wrap gap-x-3 gap-y-1 text-xs">
        {steps.map((step) => (
          <li key={step.label} className={cn("flex items-center gap-1", STEP_TONE[step.state])}>
            <span aria-hidden className={cn("size-1.5 rounded-full", STEP_DOT[step.state])} />
            {step.label}
          </li>
        ))}
      </ol>
      {CANCELLABLE.has(row.status) && (
        <button
          type="button"
          className="text-xs text-brand disabled:opacity-50"
          disabled={cancelling}
          onClick={() => void cancel()}
        >
          {cancelling ? t("transfer.cancelling") : t("transfer.cancel")}
        </button>
      )}
    </div>
  );
}

const STEP_TONE: Record<StepState, string> = {
  done: "text-text",
  current: "text-warn",
  todo: "text-text-dim",
  failed: "text-danger",
};

const STEP_DOT: Record<StepState, string> = {
  done: "bg-ok",
  current: "bg-warn",
  todo: "bg-line",
  failed: "bg-danger",
};

// ============================================================================
// Shared bits
// ============================================================================

function CopyField({ label, value }: { label: string; value: string }) {
  const t = useT();
  return (
    <div className="rounded-md border border-line bg-surface-2 p-3">
      <div className="flex items-center justify-between gap-2">
        <span className="text-xs text-text-dim">{label}</span>
        <button
          type="button"
          className="inline-flex items-center gap-1 text-xs text-brand"
          onClick={() => void copyText(value, t("transfer.copied"), t("transfer.copyFailed"))}
        >
          <Copy className="size-3.5" />
          {t("transfer.copy")}
        </button>
      </div>
      <p className="mt-1 break-all font-mono text-[13px] text-text">{value}</p>
    </div>
  );
}

async function copyText(value: string, copied: string, failed: string) {
  try {
    await navigator.clipboard.writeText(value);
    toast.success(copied);
  } catch {
    toast.error(failed);
  }
}

function ProblemLine({ problem }: { problem: Problem }) {
  return (
    <p className="text-sm text-danger">
      {problem.sentence} {problem.code && <span className="text-text-dim">{problem.code}</span>}
    </p>
  );
}
