"use client";

import { useState } from "react";
import { useT } from "@/lib/i18n";
import { Balances } from "./Balances";
import { RecentOrders } from "./RecentOrders";
import { RecentTrades } from "./RecentTrades";

export function BottomPanel({ sheet = false }: { sheet?: boolean }) {
  const t = useT();
  const [activeTab, setActiveTab] = useState("open");
  const tabs = [
    { id: "open", label: t("orders.open") },
    { id: "history", label: t("orders.history") },
    ...(!sheet ? [{ id: "trades", label: t("orders.myFills") }] : []),
    { id: "balances", label: t("orders.balances") },
  ];

  return (
    <div className="flex h-full min-h-0 flex-col bg-surface">
      <div className="flex shrink-0 border-b border-line bg-surface">
        {tabs.map((tab) => (
          <button
            key={tab.id}
            type="button"
            className={`h-9 px-3 text-sm transition-colors duration-150 ${
              activeTab === tab.id ? "border-b-2 border-brand text-text" : "text-text-dim hover:text-text"
            }`}
            onClick={() => setActiveTab(tab.id)}
          >
            {tab.label}
          </button>
        ))}
      </div>
      <div className="min-h-0 flex-1 overflow-hidden">
        <div className={activeTab === "open" ? "h-full" : "hidden"}>
          <RecentOrders mode="open" />
        </div>
        <div className={activeTab === "history" ? "h-full" : "hidden"}>
          <RecentOrders mode="history" />
        </div>
        {!sheet && (
          <div className={activeTab === "trades" ? "h-full" : "hidden"}>
            <RecentTrades />
          </div>
        )}
        <div className={activeTab === "balances" ? "h-full" : "hidden"}>
          <Balances />
        </div>
      </div>
    </div>
  );
}
