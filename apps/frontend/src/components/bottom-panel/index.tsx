"use client";

import { useState } from "react";
import { Balances } from "./Balances";
import { RecentOrders } from "./RecentOrders";
import { RecentTrades } from "./RecentTrades";

export function BottomPanel({ sheet = false }: { sheet?: boolean }) {
  const [activeTab, setActiveTab] = useState("open");
  const tabs = [
    { id: "open", label: "Lệnh mở" },
    { id: "history", label: "Lịch sử" },
    ...(!sheet ? [{ id: "trades", label: "Khớp của tôi" }] : []),
    { id: "balances", label: "Số dư" },
  ];

  return (
    <div className="flex h-full min-h-0 flex-col bg-surface">
      <div className="flex shrink-0 border-b border-line">
        {tabs.map((tab) => (
          <button
            key={tab.id}
            type="button"
            className={`h-9 px-3 text-sm ${activeTab === tab.id ? "text-text" : "text-text-dim"}`}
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
