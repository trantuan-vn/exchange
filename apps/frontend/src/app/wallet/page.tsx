"use client";

import { useMemo, useState } from "react";
import { ArrowDownUp, History, Wallet } from "lucide-react";
import { useExchangeStore } from "@/lib/store";
import { useUserBalances } from "@/lib/hooks";
import { formatAtoms, sumAtoms } from "@/lib/money";
import { VND, useTransfers } from "@/lib/transfers";
import { useT } from "@/lib/i18n";
import { PageFrame } from "@/components/shell/PageFrame";
import { DepositRow, TransferPanel, WithdrawalRow } from "@/components/transfers/TransferDialog";
import { cn } from "@/lib/utils";

function vndFirst(a: string, b: string): number {
  if (a === VND) return -1;
  if (b === VND) return 1;
  return a.localeCompare(b);
}

export default function WalletPage() {
  const t = useT();
  const isAuthenticated = useExchangeStore((state) => state.isAuthenticated);
  const tokens = useExchangeStore((state) => state.tokens);
  const markets = useExchangeStore((state) => state.markets);
  const lastTradeAtoms = useExchangeStore((state) => state.lastTradeAtoms);
  const balances = useUserBalances();
  const transfers = useTransfers();
  const [picked, setPicked] = useState<string | null>(null);

  const rows = [...balances].sort((a, b) => vndFirst(a.token_ticker, b.token_ticker));
  const tickers = useMemo(() => Object.keys(tokens).sort(vndFirst), [tokens]);
  const selected = picked ?? rows[0]?.token_ticker ?? tickers[0] ?? null;
  const vndDecimals = tokens[VND]?.decimals ?? 0;

  /** VND value of a total, only from the last trade seen on TOKEN/VND. No other currency is used. */
  const toVnd = (ticker: string, total: string): string | null => {
    if (ticker === VND) return total;
    const market = Object.values(markets).find((item) => item.base_ticker === ticker && item.quote_ticker === VND);
    const price = market ? lastTradeAtoms[market.id] : undefined;
    const decimals = tokens[ticker]?.decimals;
    if (!price || decimals === undefined) return null;
    return ((BigInt(total) * BigInt(price)) / BigInt(10) ** BigInt(decimals)).toString();
  };

  const totals = rows.map((balance) => {
    const total = sumAtoms(balance.available, balance.locked, balance.withdrawing);
    return { balance, total, vnd: toVnd(balance.token_ticker, total) };
  });
  const complete = totals.every((row) => row.vnd !== null || row.total === "0");
  const grandVnd =
    complete && totals.some((row) => row.balance.token_ticker !== VND && row.vnd !== null)
      ? sumAtoms(...totals.map((row) => row.vnd))
      : null;

  const history = useMemo(
    () =>
      [
        ...transfers.deposits.map((row) => ({ kind: "deposit" as const, at: row.created_at, row })),
        ...transfers.withdrawals.map((row) => ({ kind: "withdrawal" as const, at: row.created_at, row })),
      ].sort((a, b) => b.at.localeCompare(a.at)),
    [transfers.deposits, transfers.withdrawals]
  );

  return (
    <PageFrame icon={<Wallet />} title={t("wallet.title")}>
      {!isAuthenticated ? (
        <p className="rounded-lg border border-line bg-surface px-5 py-10 text-sm text-text">{t("wallet.login")}</p>
      ) : (
        <div className="flex flex-col gap-4">
          <div className="grid items-start gap-4 md:grid-cols-[minmax(0,1fr)_20rem]">
            <section className="rounded-lg border border-line bg-surface p-4 md:p-5">
              <h2 className="text-sm text-text-dim">{t("wallet.balances")}</h2>
              {rows.length === 0 ? (
                <p className="mt-3 text-sm text-text">{t("wallet.empty")}</p>
              ) : (
                <div className="mt-3 overflow-x-auto">
                  <table className="w-full min-w-[36rem] text-sm">
                    <thead className="text-xs text-text-dim">
                      <tr>
                        <th className="py-2 text-left font-normal">{t("wallet.asset")}</th>
                        <th className="py-2 text-right font-normal">{t("wallet.available")}</th>
                        <th className="py-2 text-right font-normal">{t("wallet.locked")}</th>
                        <th className="py-2 text-right font-normal">{t("wallet.withdrawing")}</th>
                        <th className="py-2 text-right font-normal">{t("wallet.total")}</th>
                      </tr>
                    </thead>
                    <tbody>
                      {totals.map(({ balance, total, vnd }) => {
                        const decimals = tokens[balance.token_ticker]?.decimals ?? 0;
                        return (
                          <tr
                            key={balance.token_ticker}
                            className={cn(
                              "cursor-pointer border-t border-line transition-colors duration-150 hover:bg-surface-2",
                              selected === balance.token_ticker && "bg-surface-2"
                            )}
                            onClick={() => setPicked(balance.token_ticker)}
                          >
                            <td className="py-2.5 font-medium">{balance.token_ticker}</td>
                            <td className="num py-2.5 text-[13px]">{formatAtoms(balance.available, decimals)}</td>
                            <td className="num py-2.5 text-[13px]">{formatAtoms(balance.locked, decimals)}</td>
                            <td className="num py-2.5 text-[13px]">
                              {formatAtoms(balance.withdrawing ?? "0", decimals)}
                            </td>
                            <td className="num py-2.5 text-[13px]">
                              {formatAtoms(total, decimals)}
                              {vnd !== null && balance.token_ticker !== VND && (
                                <div className="text-xs text-text-dim">≈ {formatAtoms(vnd, vndDecimals)} VND</div>
                              )}
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              )}
              {grandVnd !== null && (
                <p className="mt-3 text-right text-sm text-text-dim">
                  {t("wallet.converted")} <span className="num text-text">{formatAtoms(grandVnd, vndDecimals)}</span>{" "}
                  VND
                </p>
              )}
            </section>

            <section className="rounded-lg border border-line bg-surface p-4 md:p-5 md:sticky md:top-16">
              <div className="flex items-center justify-between gap-2">
                <h2 className="inline-flex items-center gap-1.5 text-sm text-text-dim">
                  <ArrowDownUp className="h-3.5 w-3.5" />
                  {t("wallet.transfers")}
                </h2>
                {tickers.length > 0 && (
                  <select
                    aria-label={t("wallet.asset")}
                    className="h-8 rounded-md border border-line bg-surface-2 px-2 text-sm text-text"
                    value={selected ?? ""}
                    onChange={(event) => setPicked(event.target.value)}
                  >
                    {tickers.map((ticker) => (
                      <option key={ticker} value={ticker}>
                        {ticker}
                      </option>
                    ))}
                  </select>
                )}
              </div>
              <div className="mt-3">
                {selected ? (
                  <TransferPanel key={selected} token={selected} transfers={transfers} />
                ) : (
                  <p className="text-sm text-text-dim">{t("wallet.loadingAssets")}</p>
                )}
              </div>
            </section>
          </div>

          <section className="rounded-lg border border-line bg-surface p-4 md:p-5">
            <h2 className="inline-flex items-center gap-1.5 text-sm text-text-dim">
              <History className="h-3.5 w-3.5" />
              {t("wallet.history")}
            </h2>
            {transfers.error && <p className="mt-2 text-sm text-danger">{transfers.error}</p>}
            {!transfers.loaded ? (
              <p className="mt-3 text-sm text-text-dim">{t("wallet.loadingHistory")}</p>
            ) : history.length === 0 ? (
              <p className="mt-3 text-sm text-text">{t("wallet.historyEmpty")}</p>
            ) : (
              <ul className="mt-2 divide-y divide-line">
                {history.map((item) => {
                  const decimals = tokens[item.row.token_ticker]?.decimals ?? 0;
                  return (
                    <li
                      key={`${item.kind}:${item.row.id}`}
                      className="grid items-start gap-x-6 md:grid-cols-[4.5rem_minmax(0,1fr)]"
                    >
                      <span className="pt-2 text-xs font-medium text-text-dim">
                        {item.kind === "deposit" ? t("wallet.deposit") : t("wallet.withdraw")}
                      </span>
                      {item.kind === "deposit" ? (
                        <DepositRow row={item.row} decimals={decimals} creditAt={null} />
                      ) : (
                        <WithdrawalRow row={item.row} decimals={decimals} onChanged={transfers.reload} />
                      )}
                    </li>
                  );
                })}
              </ul>
            )}
          </section>
        </div>
      )}
    </PageFrame>
  );
}
