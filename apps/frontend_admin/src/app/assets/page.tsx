"use client";

import { useCallback, useEffect, useState } from "react";
import { ReasonBox, Shell } from "@/components/Shell";
import { DualBlock, TabBar, Toast } from "@/components/desk";
import { AssetDraftPanel } from "@/components/draft";
import { Button, EmptyRow, PageHeader, Panel, fieldClass, td, th } from "@/components/ui";
import {
  confirmingSeat,
  dualBody,
  dualMessage,
  hasRole,
  loadStaff,
  opsJson,
  reasonError,
  type DualPending,
} from "@/lib/ops";
import { formatWhen } from "@/lib/labels";
import { formatTokenAmount } from "@/lib/money";
import { useI18n } from "@/lib/i18n";
import { cn } from "@/lib/utils";

type Asset = {
  ticker: string;
  decimals: number;
  name: string;
  credits_enabled: boolean | null;
  withdrawals_enabled: boolean | null;
  confirmations_credit: number | null;
  confirmations_final: number | null;
  dust_atoms: string | null;
  min_withdrawal_atoms: string | null;
  effective_at: string | null;
};
type Policy = {
  id: string;
  confirmations_credit: number;
  confirmations_final: number;
  dust_atoms: string;
  min_withdrawal_atoms: string;
  gas_atoms: string;
  hot_per_tx: string;
  hot_daily: string;
  warm_per_tx: string;
  warm_daily: string;
  account_per_tx: string;
  account_daily: string;
  announced_at: string;
  effective_at: string;
  opening: boolean;
};

const ATOM_POLICY_KEYS = new Set([
  "dust_atoms",
  "min_withdrawal_atoms",
  "gas_atoms",
  "hot_per_tx",
  "hot_daily",
  "warm_per_tx",
  "warm_daily",
  "account_per_tx",
  "account_daily",
  "recon_tolerance_atoms",
]);
type VenueBank = {
  purpose: "client" | "fee_tax" | "house";
  last4: string | null;
  declared: boolean;
};
type VenueBanks = {
  accounts: VenueBank[];
  credits_enabled: boolean | null;
  withdrawals_enabled: boolean | null;
};
type FiatFeed = {
  kind: "bank_api" | "file" | "napas" | null;
  base_url?: string | null;
  file_inbox?: string | null;
  file_outbox?: string | null;
  file_done?: string | null;
  participant_id?: string | null;
  credential_set?: boolean;
};
type CustodySource = { id: string; name: string; rpc_url?: string | null };
type CustodyAddress = { id: string; tier: string; address: string; active: boolean };
type CustodySetup = {
  credits_enabled: boolean | null;
  withdrawals_enabled: boolean | null;
  min_sources: number;
  address_pattern: string | null;
  network?: string | null;
  network_id?: string | null;
  contract?: string | null;
  cluster_addresses?: { tier: string; address: string }[];
  requires_memo?: boolean | null;
  settings?: Partial<typeof emptyPolicy> | null;
  sources: CustodySource[];
  addresses: CustodyAddress[];
  missing: string[];
  ready: boolean;
  halted: boolean;
};

const CUSTODY_TIERS = ["hot", "warm", "cold", "treasury"] as const;

const BANK_PURPOSES = ["client", "fee_tax", "house"] as const;
const FEED_KINDS = ["bank_api", "file", "napas"] as const;

function purposeKey(purpose: string) {
  if (purpose === "client") return "banks.client" as const;
  if (purpose === "fee_tax") return "banks.feeTax" as const;
  return "banks.house" as const;
}

function digitsOnly(value: string): string {
  return value.replace(/\D/g, "");
}

const emptyPolicy = {
  confirmations_credit: "3",
  confirmations_final: "6",
  dust_atoms: "0",
  min_withdrawal_atoms: "1",
  gas_atoms: "10",
  hot_per_tx: "1000000",
  hot_daily: "3000000",
  warm_per_tx: "10000000",
  warm_daily: "20000000",
  account_per_tx: "1000000000",
  account_daily: "1000000000",
  recon_tolerance_atoms: "0",
  address_pattern: "",
  network: "",
  network_id: "",
  contract: "",
};

const NETWORKS = ["sim", "bitcoin", "evm", "other"] as const;
const BITCOIN_NETWORKS = [
  "bitcoin-regtest",
  "bitcoin-signet",
  "bitcoin-testnet",
  "bitcoin-testnet4",
  "bitcoin-mainnet",
];

function bitcoinPattern(networkId: string) {
  if (networkId === "bitcoin-mainnet") return "^(bc1[02-9ac-hj-np-z]{39,59}|[13][1-9A-HJ-NP-Za-km-z]{25,34})$";
  const hrp = networkId === "bitcoin-regtest" ? "bcrt" : "tb";
  return `^(${hrp}1[02-9ac-hj-np-z]{39,59}|[mn2][1-9A-HJ-NP-Za-km-z]{25,34})$`;
}

function defaultsForNetwork(network: string) {
  if (network === "bitcoin") {
    return {
      network_id: "bitcoin-regtest",
      address_pattern: bitcoinPattern("bitcoin-regtest"),
      contract: "",
      min_withdrawal_atoms: "10000",
      gas_atoms: "2000",
    };
  }
  if (network === "evm") {
    return {
      network_id: "eip155:31337",
      address_pattern: "^0x[0-9a-fA-F]{40}$",
      contract: "",
      min_withdrawal_atoms: "1",
      gas_atoms: "2000000000000000",
    };
  }
  const base = {
    contract: "",
    min_withdrawal_atoms: emptyPolicy.min_withdrawal_atoms,
    gas_atoms: emptyPolicy.gas_atoms,
  };
  if (network === "sim") return { ...base, network_id: "sim", address_pattern: "^sim1[0-9a-f]{32}$" };
  return { ...base, network_id: "", address_pattern: "" };
}

function isRealChain(network?: string | null) {
  return network === "bitcoin" || network === "evm";
}

function tokenAmount(atoms: string | null | undefined, decimals: number, ticker: string) {
  const shown = formatTokenAmount(atoms, decimals, ticker);
  if (!shown) return atoms ?? "—";
  return `${atoms} · ${shown}`;
}

function convertedAmount(atoms: string | null | undefined, decimals: number, ticker: string) {
  return formatTokenAmount(atoms, decimals, ticker) ?? atoms ?? "—";
}

function missingLabel(
  code: string,
  t: (
    key:
      | "custody.needPolicy"
      | "custody.needSources"
      | "custody.hot"
      | "custody.cold"
      | "custody.treasury"
      | "custody.needAdapter"
      | "custody.needRpc"
      | "custody.needKey"
  ) => string
) {
  if (code === "cluster_key") return t("custody.needKey");
  if (code === "policy") return t("custody.needPolicy");
  if (code === "sources") return t("custody.needSources");
  if (code === "hot") return t("custody.hot");
  if (code === "cold") return t("custody.cold");
  if (code === "treasury") return t("custody.treasury");
  if (code === "adapter") return t("custody.needAdapter");
  if (code === "rpc") return t("custody.needRpc");
  return code;
}

function tierLabel(
  tier: string,
  t: (key: "custody.hot" | "custody.warm" | "custody.cold" | "custody.treasury") => string
) {
  if (tier === "hot") return t("custody.hot");
  if (tier === "warm") return t("custody.warm");
  if (tier === "cold") return t("custody.cold");
  if (tier === "treasury") return t("custody.treasury");
  return tier;
}

export default function AssetsPage() {
  const { t, locale } = useI18n();
  const staff = typeof window === "undefined" ? null : loadStaff();
  const canLegal = hasRole(staff, "legal");
  const canMarket = hasRole(staff, "market");
  const canRecon = hasRole(staff, "reconciliation");
  const [rows, setRows] = useState<Asset[]>([]);
  const [open, setOpen] = useState<string | null>(null);
  const [history, setHistory] = useState<Policy[]>([]);
  const [ticker, setTicker] = useState("");
  const [decimals, setDecimals] = useState("8");
  const [name, setName] = useState("");
  const [createReason, setCreateReason] = useState("");
  const [policy, setPolicy] = useState(emptyPolicy);
  const [opening, setOpening] = useState(true);
  const [memo, setMemo] = useState(false);
  const [policyReason, setPolicyReason] = useState("");
  const [note, setNote] = useState<string | null>(null);
  const [banks, setBanks] = useState<VenueBanks | null>(null);
  const [bankPurpose, setBankPurpose] = useState<(typeof BANK_PURPOSES)[number]>("client");
  const [bankNumber, setBankNumber] = useState("");
  const [bankReason, setBankReason] = useState("");
  const [fiatReason, setFiatReason] = useState("");
  const [feed, setFeed] = useState<FiatFeed | null>(null);
  const [feedKind, setFeedKind] = useState<(typeof FEED_KINDS)[number]>("bank_api");
  const [feedUrl, setFeedUrl] = useState("http://mock-bank:9093");
  const [feedInbox, setFeedInbox] = useState("/data/fiat/inbox");
  const [feedOutbox, setFeedOutbox] = useState("/data/fiat/outbox");
  const [feedDone, setFeedDone] = useState("/data/fiat/done");
  const [feedParticipant, setFeedParticipant] = useState("MOCK");
  const [feedCredential, setFeedCredential] = useState("");
  const [feedReason, setFeedReason] = useState("");
  const [custody, setCustody] = useState<CustodySetup | null>(null);
  const [sourceName, setSourceName] = useState("");
  const [sourceRpc, setSourceRpc] = useState("");
  const [sourceReason, setSourceReason] = useState("");
  const [addrTier, setAddrTier] = useState<(typeof CUSTODY_TIERS)[number]>("hot");
  const [addrValue, setAddrValue] = useState("");
  const [addrReason, setAddrReason] = useState("");
  const [custodyReason, setCustodyReason] = useState("");
  const [tab, setTab] = useState("catalog");
  const [detailTab, setDetailTab] = useState("overview");
  const vn = staff?.venue_id === "vn";
  const missingBanks = (banks?.accounts ?? []).filter((row) => !row.declared);
  const opened = rows.find((row) => row.ticker === open);
  const selectedBankPurpose =
    missingBanks.find((row) => row.purpose === bankPurpose)?.purpose ?? missingBanks[0]?.purpose;
  const fiatOpen = Boolean(banks?.credits_enabled && banks?.withdrawals_enabled);
  const clusterAddress = custody?.cluster_addresses?.find((row) => row.tier === addrTier)?.address;
  const memoBlocked = policy.network === "evm" && policy.contract.trim() !== "";
  const tokenTabs = open
    ? [
        { id: "overview", label: t("desk.overview") },
        { id: "policy", label: t("assets.policyGroup") },
        ...(open !== "VND" ? [{ id: "sources", label: t("custody.sources") }] : []),
        ...(open !== "VND" ? [{ id: "addresses", label: t("custody.addresses") }] : []),
        ...(open !== "VND" ? [{ id: "custody", label: t("custody.title") }] : []),
        ...(canLegal || canMarket ? [{ id: "draft", label: t("draft.assetTitle") }] : []),
      ]
    : [];
  const tokenOverview = opened
    ? [
        { id: "overview", label: t("assets.name"), current: opened.name, when: "—" },
        { id: "overview", label: t("assets.decimals"), current: String(opened.decimals), when: "—" },
        {
          id: opened.ticker === "VND" ? "overview" : "custody",
          label: t("assets.credits"),
          current: opened.credits_enabled ? t("assets.on") : t("assets.off"),
          when: opened.effective_at ? formatWhen(opened.effective_at, locale) : "—",
        },
        {
          id: opened.ticker === "VND" ? "overview" : "custody",
          label: t("assets.withdrawals"),
          current: opened.withdrawals_enabled ? t("assets.on") : t("assets.off"),
          when: opened.effective_at ? formatWhen(opened.effective_at, locale) : "—",
        },
        ...(opened.ticker === "VND"
          ? []
          : [
              {
                id: "policy",
                label: t("assets.confirmCredit"),
                current: opened.confirmations_credit == null ? "—" : String(opened.confirmations_credit),
                when: opened.effective_at ? formatWhen(opened.effective_at, locale) : "—",
              },
              {
                id: "policy",
                label: t("assets.confirmFinal"),
                current: opened.confirmations_final == null ? "—" : String(opened.confirmations_final),
                when: opened.effective_at ? formatWhen(opened.effective_at, locale) : "—",
              },
              {
                id: "policy",
                label: t("assets.dust"),
                current: tokenAmount(opened.dust_atoms, opened.decimals, opened.ticker),
                when: opened.effective_at ? formatWhen(opened.effective_at, locale) : "—",
              },
              {
                id: "policy",
                label: t("assets.minWd"),
                current: tokenAmount(opened.min_withdrawal_atoms, opened.decimals, opened.ticker),
                when: opened.effective_at ? formatWhen(opened.effective_at, locale) : "—",
              },
              {
                id: "policy",
                label: t("assets.network"),
                current: custody?.network
                  ? `${custody.network}${custody.network_id ? ` · ${custody.network_id}` : ""}`
                  : "—",
                when: "—",
              },
            ]),
        {
          id: "sources",
          label: t("custody.sources"),
          current: String(custody?.sources.length ?? 0),
          when: "—",
        },
        {
          id: "addresses",
          label: t("custody.addresses"),
          current: String(custody?.addresses.length ?? 0),
          when: "—",
        },
      ]
    : [];

  const load = useCallback(async () => {
    const { ok, body } = await opsJson<{ assets?: Asset[] }>("/ops/assets");
    setRows(ok ? (body.assets ?? []) : []);
    if (loadStaff()?.venue_id === "vn") {
      const next = await opsJson<VenueBanks>("/ops/venue/banks");
      setBanks(
        next.ok
          ? next.body
          : {
              accounts: BANK_PURPOSES.map((purpose) => ({ purpose, last4: null, declared: false })),
              credits_enabled: null,
              withdrawals_enabled: null,
            }
      );
      const feedNext = await opsJson<FiatFeed>("/ops/venue/fiat-feed");
      if (feedNext.ok) {
        setFeed(feedNext.body);
        if (feedNext.body.kind) setFeedKind(feedNext.body.kind);
        if (feedNext.body.base_url) setFeedUrl(feedNext.body.base_url);
        if (feedNext.body.file_inbox) setFeedInbox(feedNext.body.file_inbox);
        if (feedNext.body.file_outbox) setFeedOutbox(feedNext.body.file_outbox);
        if (feedNext.body.file_done) setFeedDone(feedNext.body.file_done);
        if (feedNext.body.participant_id) setFeedParticipant(feedNext.body.participant_id);
      } else {
        setFeed({ kind: null });
      }
    }
  }, []);

  useEffect(() => {
    void load();
    const params = new URLSearchParams(window.location.search);
    const pageTab = params.get("tab");
    const token = params.get("token");
    if (pageTab === "create" || pageTab === "banks" || pageTab === "feed" || pageTab === "catalog") setTab(pageTab);
    if (token) {
      const nextDetail =
        pageTab === "policy" ||
        pageTab === "sources" ||
        pageTab === "addresses" ||
        pageTab === "custody" ||
        pageTab === "draft" ||
        pageTab === "overview"
          ? pageTab
          : "overview";
      void show(token, nextDetail);
    }
    void opsJson<{ open?: DualPending[] }>("/ops/dual").then((body) => {
      const waiting = body.ok ? (body.body.open ?? []) : [];
      const created = waiting.find((item) => item.kind === "asset_create");
      if (created?.target) setTicker(created.target);
      if (!token && created) setTab("create");
      const bank = waiting.find((item) => item.kind === "venue_bank");
      if (bank?.target) setBankPurpose(bank.target as (typeof BANK_PURPOSES)[number]);
      if (!token && !pageTab && bank) setTab("banks");
      const feedWait = waiting.find((item) => item.kind === "fiat_feed");
      if (!token && !pageTab && feedWait) setTab("feed");
      const policy = waiting.find(
        (item) =>
          item.kind === "asset_policy" ||
          item.kind === "chain_source" ||
          item.kind === "operating_address" ||
          item.kind === "asset_edit" ||
          item.kind === "asset_remove"
      );
      const openTicker = policy?.target?.split(":")[0];
      if (!token && openTicker) {
        const nextDetail =
          policy?.kind === "chain_source"
            ? "sources"
            : policy?.kind === "operating_address"
              ? "addresses"
              : policy?.kind === "asset_edit" || policy?.kind === "asset_remove"
                ? "draft"
                : "policy";
        void show(openTicker, nextDetail);
      }
      const source = waiting.find((item) => item.kind === "chain_source");
      const sourceLabel = source?.target?.split(":")[1];
      if (sourceLabel) setSourceName(sourceLabel);
      const address = waiting.find((item) => item.kind === "operating_address");
      const tier = address?.target?.split(":")[1];
      if (tier === "hot" || tier === "warm" || tier === "cold" || tier === "treasury") setAddrTier(tier);
    });
  }, [load]);

  async function show(next: string, nextTab = "overview") {
    setOpen(next);
    setDetailTab(nextTab);
    setTab("catalog");
    const { ok, body } = await opsJson<{ policies?: Policy[] }>(`/ops/assets/${next}/policies`);
    setHistory(ok ? (body.policies ?? []) : []);
    if (next === "VND") {
      setCustody(null);
      return;
    }
    const setup = await opsJson<CustodySetup>(`/ops/assets/${next}/custody`);
    setCustody(setup.ok ? setup.body : null);
    if (next !== open) {
      const declared = setup.ok && setup.body.network ? setup.body : null;
      setPolicy(
        declared
          ? {
              ...emptyPolicy,
              ...defaultsForNetwork(declared.network ?? ""),
              ...declared.settings,
              network: declared.network ?? "",
              network_id: declared.network_id ?? "",
              contract: declared.contract ?? "",
              address_pattern: declared.address_pattern ?? "",
            }
          : emptyPolicy
      );
      setMemo(Boolean(declared?.requires_memo));
      setAddrValue("");
      setSourceRpc("");
    }
  }

  async function create(pending?: DualPending | null) {
    if (!confirmingSeat(pending)) {
      const problem = reasonError(createReason);
      if (problem) return setNote(t(problem));
    }
    const { ok, status, body } = await opsJson<{ code?: string }>("/ops/assets", {
      method: "POST",
      body: JSON.stringify(
        dualBody(pending, {
          ticker,
          decimals: Number(decimals),
          name,
          reason: createReason,
        })
      ),
    });
    setNote(
      dualMessage(
        ok,
        status,
        body.code,
        t("action.recorded"),
        t("dual.wait"),
        t("markets.self"),
        body.code || t("kyc.forbidden")
      )
    );
    if (ok) {
      setTicker("");
      setName("");
      await load();
    }
  }

  async function insertPolicy(pending?: DualPending | null) {
    if (!open && !pending?.payload) return;
    if (!confirmingSeat(pending)) {
      const problem = reasonError(policyReason);
      if (problem) return setNote(t(problem));
    }
    const { ok, body } = await opsJson<{ code?: string; error?: string }>("/ops/assets/policies", {
      method: "POST",
      body: JSON.stringify(
        dualBody(pending, {
          token: open,
          ...policy,
          confirmations_credit: Number(policy.confirmations_credit),
          confirmations_final: Number(policy.confirmations_final),
          network: policy.network,
          network_id: policy.network_id.trim(),
          contract: policy.contract.trim() || null,
          requires_memo: memo && !memoBlocked,
          opening,
          reason: policyReason,
        })
      ),
    });
    const detail = body.error && body.error !== body.code ? ` · ${body.error}` : "";
    setNote(ok ? t("action.recorded") : body.code ? `${body.code}${detail}` : t("kyc.forbidden"));
    if (ok && open) {
      await show(open);
      await load();
    }
  }

  async function addSource(pending?: DualPending | null) {
    if (!open && !pending?.payload) return;
    if (!confirmingSeat(pending)) {
      const problem = reasonError(sourceReason);
      if (problem) return setNote(t(problem));
    }
    const { ok, body } = await opsJson<{ code?: string }>("/ops/assets/sources", {
      method: "POST",
      body: JSON.stringify(
        dualBody(pending, {
          token: open,
          name: sourceName,
          rpc_url: sourceRpc.trim() || null,
          reason: sourceReason,
        })
      ),
    });
    setNote(ok ? t("action.recorded") : body.code || t("kyc.forbidden"));
    if (ok) {
      setSourceName("");
      setSourceRpc("");
      setSourceReason("");
      if (open) await show(open);
    }
  }

  async function addAddress(pending?: DualPending | null) {
    if (!open && !pending?.payload) return;
    if (!confirmingSeat(pending)) {
      const problem = reasonError(addrReason);
      if (problem) return setNote(t(problem));
    }
    const { ok, body } = await opsJson<{ code?: string }>("/ops/assets/addresses", {
      method: "POST",
      body: JSON.stringify(
        dualBody(pending, {
          token: open,
          tier: addrTier,
          address: addrValue,
          reason: addrReason,
        })
      ),
    });
    setNote(ok ? t("action.recorded") : body.code || t("kyc.forbidden"));
    if (ok) {
      setAddrValue("");
      setAddrReason("");
      if (open) await show(open);
    }
  }

  async function enableCustody() {
    if (!open) return;
    const problem = reasonError(custodyReason);
    if (problem) return setNote(t(problem));
    const { ok, body } = await opsJson<{ code?: string }>("/ops/assets/custody", {
      method: "POST",
      body: JSON.stringify({ token: open, reason: custodyReason }),
    });
    setNote(ok ? t("action.recorded") : body.code || t("kyc.forbidden"));
    if (ok) {
      setCustodyReason("");
      await show(open);
      await load();
    }
  }

  async function declareBank(pending?: DualPending | null) {
    if (!confirmingSeat(pending)) {
      const problem = reasonError(bankReason);
      if (problem) return setNote(t(problem));
    }
    const digits = digitsOnly(bankNumber);
    if (!pending?.payload && (digits.length < 6 || digits.length > 20)) return setNote(t("banks.digits"));
    const purpose = selectedBankPurpose;
    if (!purpose && !pending?.payload) return;
    const { ok, body } = await opsJson<{ code?: string }>("/ops/venue/banks", {
      method: "POST",
      body: JSON.stringify(
        dualBody(pending, {
          purpose,
          account_number: digits,
          reason: bankReason,
        })
      ),
    });
    setNote(ok ? t("action.recorded") : body.code || t("kyc.forbidden"));
    if (ok) {
      setBankNumber("");
      setBankReason("");
      await load();
    }
  }

  async function saveFeed(pending?: DualPending | null) {
    if (!confirmingSeat(pending)) {
      const problem = reasonError(feedReason);
      if (problem) return setNote(t(problem));
    }
    const { ok, body } = await opsJson<{ code?: string }>("/ops/venue/fiat-feed", {
      method: "POST",
      body: JSON.stringify(
        dualBody(pending, {
          kind: feedKind,
          base_url: feedKind === "file" ? null : feedUrl,
          file_inbox: feedKind === "file" ? feedInbox : null,
          file_outbox: feedKind === "file" ? feedOutbox : null,
          file_done: feedKind === "file" ? feedDone : null,
          participant_id: feedKind === "napas" ? feedParticipant : null,
          credential: feedCredential || null,
          reason: feedReason,
        })
      ),
    });
    setNote(ok ? t("action.recorded") : body.code || t("kyc.forbidden"));
    if (ok) {
      setFeedCredential("");
      setFeedReason("");
      await load();
    }
  }

  async function enableFiat() {
    const problem = reasonError(fiatReason);
    if (problem) return setNote(t(problem));
    const { ok, body } = await opsJson<{ code?: string }>("/ops/venue/fiat", {
      method: "POST",
      body: JSON.stringify({ reason: fiatReason }),
    });
    setNote(ok ? t("action.recorded") : body.code || t("kyc.forbidden"));
    if (ok) {
      setFiatReason("");
      await load();
    }
  }

  return (
    <Shell roles={["market", "reconciliation", "legal"]}>
      <PageHeader title={t("nav.assets")} />
      <TabBar
        tabs={[
          { id: "catalog", label: t("desk.catalog") },
          ...(canLegal || canMarket ? [{ id: "create", label: t("desk.create") }] : []),
          ...(vn
            ? [
                { id: "banks", label: t("desk.banks") },
                { id: "feed", label: t("desk.feed") },
              ]
            : []),
        ]}
        value={tab}
        onChange={setTab}
      />
      {tab === "banks" && vn && banks && (
        <Panel className="mb-4 space-y-3 p-4">
          <p className="text-sm font-medium">{t("banks.title")}</p>
          <p className="text-sm text-text-dim">{t("banks.lead")}</p>
          <table className="w-full text-sm">
            <thead>
              <tr className="border-b border-line">
                <th className={th}>{t("banks.purpose")}</th>
                <th className={th}>{t("banks.last4")}</th>
              </tr>
            </thead>
            <tbody>
              {BANK_PURPOSES.map((purpose) => {
                const row = banks.accounts.find((item) => item.purpose === purpose);
                return (
                  <tr key={purpose} className="border-b border-line last:border-0">
                    <td className={td}>{t(purposeKey(purpose))}</td>
                    <td className={`${td} num`}>{row?.declared ? `••••${row.last4 ?? ""}` : t("banks.missing")}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
          {canLegal && missingBanks.length > 0 && (
            <>
              <div className="grid gap-2 sm:grid-cols-2">
                <label className="text-xs text-text-dim">
                  {t("banks.purpose")}
                  <select
                    className={cn(fieldClass, "mt-1")}
                    value={selectedBankPurpose ?? ""}
                    onChange={(event) => setBankPurpose(event.target.value as (typeof BANK_PURPOSES)[number])}
                  >
                    {missingBanks.map((row) => (
                      <option key={row.purpose} value={row.purpose}>
                        {t(purposeKey(row.purpose))}
                      </option>
                    ))}
                  </select>
                </label>
                <label className="text-xs text-text-dim">
                  {t("banks.number")}
                  <input
                    className={cn(fieldClass, "mt-1")}
                    inputMode="numeric"
                    autoComplete="off"
                    value={bankNumber}
                    onChange={(event) => setBankNumber(event.target.value)}
                  />
                </label>
              </div>
              <DualBlock
                role="legal"
                kind="venue_bank"
                target={selectedBankPurpose ?? ""}
                reason={bankReason}
                onReason={setBankReason}
                needReason
                confirmLabel={t("banks.declare")}
                disabled={!staff?.may_approve || digitsOnly(bankNumber).length < 6}
                onConfirm={(pending) => void declareBank(pending)}
              />
            </>
          )}
          {fiatOpen ? (
            <p className="text-sm text-ok">{t("banks.enabled")}</p>
          ) : missingBanks.length > 0 ? (
            <p className="text-sm text-text-dim">{t("banks.needThree")}</p>
          ) : hasRole(staff, "reconciliation") ? (
            <div className="space-y-3">
              <ReasonBox value={fiatReason} onChange={setFiatReason} />
              <Button type="button" disabled={!staff?.may_approve} onClick={() => void enableFiat()}>
                {t("banks.enable")}
              </Button>
            </div>
          ) : null}
        </Panel>
      )}
      {tab === "feed" && vn && feed && (
        <Panel className="mb-4 space-y-3 p-4">
          <p className="text-sm font-medium">{t("feed.title")}</p>
          <p className="text-sm text-text-dim">{t("feed.lead")}</p>
          <p className="text-sm text-text-dim">{t("feed.mockHint")}</p>
          {feed.kind ? (
            <p className="text-sm text-ok">
              {t("feed.current")}:{" "}
              {feed.kind === "bank_api" ? t("feed.bankApi") : feed.kind === "file" ? t("feed.file") : t("feed.napas")}
            </p>
          ) : (
            <p className="text-sm text-text-dim">{t("feed.none")}</p>
          )}
          {canRecon && (
            <>
              <label className="text-xs text-text-dim">
                {t("feed.kind")}
                <select
                  className={cn(fieldClass, "mt-1")}
                  value={feedKind}
                  onChange={(event) => setFeedKind(event.target.value as (typeof FEED_KINDS)[number])}
                >
                  <option value="bank_api">{t("feed.bankApi")}</option>
                  <option value="file">{t("feed.file")}</option>
                  <option value="napas">{t("feed.napas")}</option>
                </select>
              </label>
              {feedKind !== "file" && (
                <label className="text-xs text-text-dim">
                  {t("feed.baseUrl")}
                  <input
                    className={cn(fieldClass, "mt-1")}
                    value={feedUrl}
                    onChange={(event) => setFeedUrl(event.target.value)}
                  />
                </label>
              )}
              {feedKind === "napas" && (
                <label className="text-xs text-text-dim">
                  {t("feed.participant")}
                  <input
                    className={cn(fieldClass, "mt-1")}
                    value={feedParticipant}
                    onChange={(event) => setFeedParticipant(event.target.value)}
                  />
                </label>
              )}
              {feedKind === "file" && (
                <div className="grid gap-2 sm:grid-cols-3">
                  <label className="text-xs text-text-dim">
                    {t("feed.inbox")}
                    <input
                      className={cn(fieldClass, "mt-1")}
                      value={feedInbox}
                      onChange={(event) => setFeedInbox(event.target.value)}
                    />
                  </label>
                  <label className="text-xs text-text-dim">
                    {t("feed.outbox")}
                    <input
                      className={cn(fieldClass, "mt-1")}
                      value={feedOutbox}
                      onChange={(event) => setFeedOutbox(event.target.value)}
                    />
                  </label>
                  <label className="text-xs text-text-dim">
                    {t("feed.done")}
                    <input
                      className={cn(fieldClass, "mt-1")}
                      value={feedDone}
                      onChange={(event) => setFeedDone(event.target.value)}
                    />
                  </label>
                </div>
              )}
              {feedKind !== "file" && (
                <label className="text-xs text-text-dim">
                  {t("feed.credential")}
                  <input
                    className={cn(fieldClass, "mt-1")}
                    type="password"
                    autoComplete="off"
                    value={feedCredential}
                    onChange={(event) => setFeedCredential(event.target.value)}
                  />
                  {feed.credential_set ? <span className="mt-1 block">{t("feed.credentialSet")}</span> : null}
                </label>
              )}
              <DualBlock
                role="reconciliation"
                kind="fiat_feed"
                target="venue"
                reason={feedReason}
                onReason={setFeedReason}
                needReason
                confirmLabel={t("feed.save")}
                disabled={!staff?.may_approve}
                onConfirm={(pending) => void saveFeed(pending)}
              />
            </>
          )}
        </Panel>
      )}
      {tab === "create" && (canLegal || canMarket) && (
        <Panel className="mb-4 space-y-3 p-4">
          <p className="text-sm font-medium">{t("assets.create")}</p>
          <div className="grid gap-2 sm:grid-cols-3">
            <label className="text-xs text-text-dim">
              {t("assets.ticker")}
              <input
                className={cn(fieldClass, "mt-1")}
                value={ticker}
                onChange={(event) => setTicker(event.target.value.toUpperCase())}
              />
            </label>
            <label className="text-xs text-text-dim">
              {t("assets.decimals")}
              <input
                className={cn(fieldClass, "mt-1")}
                value={decimals}
                onChange={(event) => setDecimals(event.target.value)}
              />
            </label>
            <label className="text-xs text-text-dim">
              {t("assets.name")}
              <input
                className={cn(fieldClass, "mt-1")}
                value={name}
                onChange={(event) => setName(event.target.value)}
              />
            </label>
          </div>
          <DualBlock
            role="legal"
            peerRole="market"
            kind="asset_create"
            target={ticker}
            reason={createReason}
            onReason={setCreateReason}
            needReason
            confirmLabel={t("assets.create")}
            disabled={!staff?.may_approve || !ticker || !name}
            onConfirm={(pending) => void create(pending)}
          />
        </Panel>
      )}
      {tab === "catalog" && (
        <>
          <Panel className="mb-4">
            <table className="w-full min-w-[760px] text-sm">
              <thead>
                <tr className="border-b border-line">
                  <th className={th}>{t("assets.ticker")}</th>
                  <th className={th}>{t("assets.name")}</th>
                  <th className={`${th} text-right`}>{t("assets.decimals")}</th>
                  <th className={th}>{t("assets.credits")}</th>
                  <th className={th}>{t("assets.withdrawals")}</th>
                  <th className={`${th} text-right`}>{t("assets.dust")}</th>
                  <th className={th}>{t("fees.effective")}</th>
                </tr>
              </thead>
              <tbody>
                {rows.length === 0 && <EmptyRow colSpan={7}>{t("assets.empty")}</EmptyRow>}
                {rows.map((row) => (
                  <tr
                    key={row.ticker}
                    className={cn(
                      "cursor-pointer border-b border-line last:border-0",
                      open === row.ticker && "bg-surface-2"
                    )}
                    onClick={() => void show(row.ticker)}
                  >
                    <td className={`${td} font-medium`}>{row.ticker}</td>
                    <td className={td}>{row.name}</td>
                    <td className={`${td} num text-right`}>{row.decimals}</td>
                    <td className={td}>{row.credits_enabled ? t("assets.on") : t("assets.off")}</td>
                    <td className={td}>{row.withdrawals_enabled ? t("assets.on") : t("assets.off")}</td>
                    <td className={`${td} num text-right`}>
                      {row.ticker === "VND"
                        ? t("assets.notApplicable")
                        : tokenAmount(row.dust_atoms, row.decimals, row.ticker)}
                    </td>
                    <td className={td}>{formatWhen(row.effective_at, locale)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </Panel>
          {open && opened && (
            <div className="mb-4 space-y-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <p className="text-sm font-medium">
                  {opened.ticker} · {opened.name}
                </p>
                <button
                  type="button"
                  className="text-sm text-brand"
                  onClick={() => {
                    setOpen(null);
                    setHistory([]);
                    setCustody(null);
                    setDetailTab("overview");
                  }}
                >
                  {t("assets.close")}
                </button>
              </div>
              <TabBar tabs={tokenTabs} value={detailTab} onChange={setDetailTab} />
              {detailTab === "overview" && (
                <section>
                  <p className="mb-3 text-sm text-text-dim">{t("assets.overviewHint")}</p>
                  <Panel>
                    <table className="w-full text-sm">
                      <thead>
                        <tr className="border-b border-line">
                          <th className={th}>{t("desk.overview")}</th>
                          <th className={th}>{t("risk.current")}</th>
                          <th className={th}>{t("params.effective")}</th>
                          <th className={th} />
                        </tr>
                      </thead>
                      <tbody>
                        {tokenOverview
                          .filter(
                            (row) =>
                              open !== "VND" || (row.id !== "sources" && row.id !== "addresses" && row.id !== "custody")
                          )
                          .map((row) => (
                            <tr key={row.label} className="border-b border-line last:border-0">
                              <td className={td}>{row.label}</td>
                              <td className={`${td} num`}>{row.current}</td>
                              <td className={`${td} num text-text-dim`}>{row.when}</td>
                              <td className={td}>
                                {row.id !== "overview" ? (
                                  <button
                                    type="button"
                                    className="text-sm text-brand"
                                    onClick={() => setDetailTab(row.id)}
                                  >
                                    {t("desk.open")}
                                  </button>
                                ) : null}
                              </td>
                            </tr>
                          ))}
                      </tbody>
                    </table>
                  </Panel>
                </section>
              )}
              {detailTab === "draft" && (canLegal || canMarket) && (
                <AssetDraftPanel
                  key={opened.ticker}
                  asset={opened}
                  revision={rows}
                  onSaved={async (next) => {
                    await load();
                    await show(next, "draft");
                    setNote(t("draft.saved"));
                  }}
                  onRemoved={async () => {
                    setOpen(null);
                    setHistory([]);
                    setCustody(null);
                    await load();
                    setNote(t("draft.removed"));
                  }}
                />
              )}
            </div>
          )}
          {open && detailTab === "policy" && open === "VND" && (
            <Panel className="mb-4 space-y-3 p-4">
              <p className="text-sm font-medium">
                {t("assets.policyGroup")} · {open}
              </p>
              <p className="text-sm text-text-dim">{t("assets.fiatPolicy")}</p>
              {vn && (
                <div className="flex flex-wrap gap-3 text-sm">
                  <button type="button" className="text-brand" onClick={() => setTab("banks")}>
                    {t("assets.fiatBanks")}
                  </button>
                  <button type="button" className="text-brand" onClick={() => setTab("feed")}>
                    {t("assets.fiatFeed")}
                  </button>
                </div>
              )}
            </Panel>
          )}
          {open && detailTab === "policy" && open !== "VND" && opened && (
            <Panel className="mb-4 space-y-3 p-4">
              <p className="text-sm font-medium">
                {t("assets.history")} · {open}
              </p>
              <p className="text-xs text-text-dim">{t("assets.hintAtoms")}</p>
              <table className="w-full text-sm">
                <thead>
                  <tr className="border-b border-line">
                    <th className={th}>{t("assets.confirmCredit")}</th>
                    <th className={th}>{t("assets.confirmFinal")}</th>
                    <th className={th}>{t("assets.dust")}</th>
                    <th className={th}>{t("assets.minWd")}</th>
                    <th className={th}>{t("fees.effective")}</th>
                  </tr>
                </thead>
                <tbody>
                  {history.length === 0 && <EmptyRow colSpan={5}>{t("assets.empty")}</EmptyRow>}
                  {history.map((row) => (
                    <tr key={row.id} className="border-b border-line last:border-0">
                      <td className={`${td} num`}>{row.confirmations_credit}</td>
                      <td className={`${td} num`}>{row.confirmations_final}</td>
                      <td className={`${td} num`}>
                        <div>{row.dust_atoms}</div>
                        <div className="text-xs text-text-dim">
                          {convertedAmount(row.dust_atoms, opened.decimals, opened.ticker)}
                        </div>
                      </td>
                      <td className={`${td} num`}>
                        <div>{row.min_withdrawal_atoms}</div>
                        <div className="text-xs text-text-dim">
                          {convertedAmount(row.min_withdrawal_atoms, opened.decimals, opened.ticker)}
                        </div>
                      </td>
                      <td className={td}>{formatWhen(row.effective_at, locale)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
              {(canMarket || canRecon) && (
                <>
                  <p className="text-sm font-medium">{t("assets.policy")}</p>
                  <p className="text-xs text-text-dim">{t("assets.hintAtoms")}</p>
                  <div className="grid gap-2 sm:grid-cols-2">
                    <label className="text-xs text-text-dim">
                      {t("assets.network")}
                      <select
                        className={cn(fieldClass, "mt-1")}
                        value={policy.network}
                        onChange={(event) => {
                          const network = event.target.value;
                          setPolicy((current) => ({ ...current, network, ...defaultsForNetwork(network) }));
                        }}
                      >
                        <option value="" disabled>
                          {t("assets.networkPick")}
                        </option>
                        {NETWORKS.map((network) => (
                          <option key={network} value={network}>
                            {network}
                          </option>
                        ))}
                      </select>
                    </label>
                    <label className="text-xs text-text-dim">
                      {t("assets.networkId")}
                      {policy.network === "bitcoin" ? (
                        <select
                          className={cn(fieldClass, "mt-1")}
                          value={policy.network_id}
                          onChange={(event) => {
                            const id = event.target.value;
                            setPolicy((current) => ({
                              ...current,
                              network_id: id,
                              address_pattern: bitcoinPattern(id),
                            }));
                          }}
                        >
                          {BITCOIN_NETWORKS.map((id) => (
                            <option key={id} value={id}>
                              {id}
                            </option>
                          ))}
                        </select>
                      ) : (
                        <input
                          className={cn(fieldClass, "mt-1")}
                          value={policy.network_id}
                          disabled={!policy.network || policy.network === "sim"}
                          onChange={(event) => setPolicy((current) => ({ ...current, network_id: event.target.value }))}
                        />
                      )}
                    </label>
                    {(policy.network === "evm" || policy.network === "other") && (
                      <label className="text-xs text-text-dim">
                        {t("assets.contract")}
                        <input
                          className={cn(fieldClass, "mt-1")}
                          value={policy.contract}
                          onChange={(event) => setPolicy((current) => ({ ...current, contract: event.target.value }))}
                        />
                      </label>
                    )}
                    {(
                      [
                        ["confirmations_credit", "assets.confirmCredit"],
                        ["confirmations_final", "assets.confirmFinal"],
                        ["dust_atoms", "assets.dust"],
                        ["min_withdrawal_atoms", "assets.minWd"],
                        ["gas_atoms", "assets.gas"],
                        ["hot_per_tx", "assets.hotTx"],
                        ["hot_daily", "assets.hotDaily"],
                        ["warm_per_tx", "assets.warmTx"],
                        ["warm_daily", "assets.warmDaily"],
                        ["account_per_tx", "assets.acctTx"],
                        ["account_daily", "assets.acctDaily"],
                        ["recon_tolerance_atoms", "assets.tolerance"],
                        ["address_pattern", "assets.pattern"],
                      ] as const
                    ).map(([key, label]) => (
                      <label key={key} className="text-xs text-text-dim">
                        {t(label)}
                        <input
                          className={cn(fieldClass, "mt-1")}
                          value={policy[key]}
                          onChange={(event) => setPolicy((current) => ({ ...current, [key]: event.target.value }))}
                        />
                        {ATOM_POLICY_KEYS.has(key) ? (
                          <span className="mt-1 block text-xs text-text">
                            {t("assets.equalsToken")} {convertedAmount(policy[key], opened.decimals, opened.ticker)}
                          </span>
                        ) : null}
                      </label>
                    ))}
                  </div>
                  {policy.network === "bitcoin" && <p className="text-xs text-text-dim">{t("assets.hintBitcoin")}</p>}
                  {policy.network === "evm" && <p className="text-xs text-text-dim">{t("assets.hintEvm")}</p>}
                  {policy.network === "other" && <p className="text-xs text-text-dim">{t("assets.hintOther")}</p>}
                  <label className="flex items-center gap-2 text-sm">
                    <input type="checkbox" checked={opening} onChange={(event) => setOpening(event.target.checked)} />
                    {t("assets.opening")}
                  </label>
                  <label className="flex items-center gap-2 text-sm">
                    <input
                      type="checkbox"
                      checked={memo && !memoBlocked}
                      disabled={memoBlocked}
                      onChange={(event) => setMemo(event.target.checked)}
                    />
                    {t("assets.memo")}
                  </label>
                  <DualBlock
                    role="market"
                    peerRole="reconciliation"
                    kind="asset_policy"
                    target={open ?? ""}
                    reason={policyReason}
                    onReason={setPolicyReason}
                    needReason
                    confirmLabel={t("assets.policy")}
                    disabled={!staff?.may_approve || !policy.network || !policy.network_id.trim()}
                    onConfirm={(pending) => void insertPolicy(pending)}
                  />
                </>
              )}
            </Panel>
          )}
          {open &&
            open !== "VND" &&
            !custody &&
            (detailTab === "sources" || detailTab === "addresses" || detailTab === "custody") && (
              <p className="mb-4 text-sm text-text-dim">{t("assets.empty")}</p>
            )}
          {open && open !== "VND" && custody && detailTab === "sources" && (
            <Panel className="mb-4 space-y-4 p-4">
              <div>
                <p className="text-sm font-medium">{t("custody.sources")}</p>
                <table className="mt-2 w-full text-sm">
                  <thead>
                    <tr className="border-b border-line">
                      <th className={th}>{t("custody.sourceName")}</th>
                      <th className={th}>{t("custody.rpcUrl")}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {custody.sources.length === 0 && <EmptyRow colSpan={2}>{t("custody.sourcesEmpty")}</EmptyRow>}
                    {custody.sources.map((row) => (
                      <tr key={row.id} className="border-b border-line last:border-0">
                        <td className={td}>{row.name}</td>
                        <td className={`${td} num`}>{row.rpc_url || "—"}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
                {(canMarket || canRecon) && (
                  <div className="mt-3 space-y-3">
                    <label className="text-xs text-text-dim">
                      {t("custody.sourceName")}
                      <input
                        className={cn(fieldClass, "mt-1")}
                        value={sourceName}
                        onChange={(event) => setSourceName(event.target.value)}
                      />
                    </label>
                    {custody.network !== "sim" && (
                      <label className="block text-xs text-text-dim">
                        {t("custody.rpcUrl")}
                        <input
                          className={cn(fieldClass, "mt-1")}
                          value={sourceRpc}
                          autoComplete="off"
                          placeholder="http://"
                          onChange={(event) => setSourceRpc(event.target.value)}
                        />
                      </label>
                    )}
                    <DualBlock
                      role="market"
                      peerRole="reconciliation"
                      kind="chain_source"
                      target={`${open ?? ""}:${sourceName.trim()}`}
                      reason={sourceReason}
                      onReason={setSourceReason}
                      needReason
                      confirmLabel={t("custody.addSource")}
                      disabled={
                        !staff?.may_approve || !sourceName.trim() || (isRealChain(custody.network) && !sourceRpc.trim())
                      }
                      onConfirm={(pending) => void addSource(pending)}
                    />
                  </div>
                )}
              </div>
            </Panel>
          )}
          {open && open !== "VND" && custody && detailTab === "addresses" && (
            <Panel className="mb-4 space-y-4 p-4">
              <div>
                <p className="text-sm font-medium">{t("custody.addresses")}</p>
                <table className="mt-2 w-full text-sm">
                  <thead>
                    <tr className="border-b border-line">
                      <th className={th}>{t("custody.tier")}</th>
                      <th className={th}>{t("custody.address")}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {custody.addresses.length === 0 && <EmptyRow colSpan={2}>{t("custody.addressesEmpty")}</EmptyRow>}
                    {custody.addresses.map((row) => (
                      <tr key={row.id} className="border-b border-line last:border-0">
                        <td className={td}>{tierLabel(row.tier, t)}</td>
                        <td className={`${td} num`}>{row.address}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
                {(canMarket || canRecon) && (
                  <div className="mt-3 space-y-3">
                    <div className="grid gap-2 sm:grid-cols-2">
                      <label className="text-xs text-text-dim">
                        {t("custody.tier")}
                        <select
                          className={cn(fieldClass, "mt-1")}
                          value={addrTier}
                          onChange={(event) => setAddrTier(event.target.value as (typeof CUSTODY_TIERS)[number])}
                        >
                          {CUSTODY_TIERS.map((tier) => (
                            <option key={tier} value={tier}>
                              {tierLabel(tier, t)}
                            </option>
                          ))}
                        </select>
                      </label>
                      <label className="text-xs text-text-dim">
                        {t("custody.address")}
                        <input
                          className={cn(fieldClass, "mt-1")}
                          value={addrValue}
                          onChange={(event) => setAddrValue(event.target.value)}
                        />
                      </label>
                    </div>
                    {clusterAddress && (
                      <p className="break-all text-xs text-text-dim">
                        {t("custody.clusterAddress")}:{" "}
                        <button
                          type="button"
                          className="num text-left underline"
                          onClick={() => setAddrValue(clusterAddress)}
                        >
                          {clusterAddress}
                        </button>
                      </p>
                    )}
                    <DualBlock
                      role="market"
                      peerRole="reconciliation"
                      kind="operating_address"
                      target={`${open ?? ""}:${addrTier}`}
                      reason={addrReason}
                      onReason={setAddrReason}
                      needReason
                      confirmLabel={t("custody.addAddress")}
                      disabled={!staff?.may_approve || !addrValue.trim()}
                      onConfirm={(pending) => void addAddress(pending)}
                    />
                  </div>
                )}
              </div>
            </Panel>
          )}
          {open && open !== "VND" && custody && detailTab === "custody" && (
            <Panel className="mb-4 space-y-4 p-4">
              <div>
                <p className="text-sm font-medium">
                  {t("custody.title")} · {open}
                </p>
                <p className="mt-1 text-sm text-text-dim">{t("custody.lead")}</p>
                {custody.network && (
                  <p className="mt-1 text-xs text-text-dim">
                    {t("assets.network")}: <span className="num">{custody.network}</span>
                    {custody.network_id ? ` · ${custody.network_id}` : ""}
                  </p>
                )}
                {custody.contract && (
                  <p className="mt-1 text-xs text-text-dim">
                    {t("assets.contract")}: <span className="num">{custody.contract}</span>
                  </p>
                )}
                {custody.address_pattern && (
                  <p className="mt-1 text-xs text-text-dim">
                    {t("assets.pattern")}: <span className="num">{custody.address_pattern}</span>
                  </p>
                )}
              </div>
              {custody.credits_enabled && custody.withdrawals_enabled ? (
                <p className="text-sm text-ok">{t("custody.enabled")}</p>
              ) : custody.halted ? (
                <p className="text-sm text-warn">{t("custody.halted")}</p>
              ) : custody.ready ? (
                <p className="text-sm text-ok">{t("custody.ready")}</p>
              ) : (
                <p className="text-sm text-text-dim">
                  {t("custody.missing")}: {custody.missing.map((code) => missingLabel(code, t)).join(", ")}
                </p>
              )}
              {canRecon && !custody.credits_enabled && !custody.halted && (
                <div className="space-y-3">
                  <ReasonBox value={custodyReason} onChange={setCustodyReason} />
                  <Button
                    type="button"
                    disabled={!staff?.may_approve || !custody.ready}
                    onClick={() => void enableCustody()}
                  >
                    {t("custody.enable")}
                  </Button>
                </div>
              )}
            </Panel>
          )}
        </>
      )}
      <Toast text={note} />
    </Shell>
  );
}
