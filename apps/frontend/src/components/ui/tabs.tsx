"use client";

import * as React from "react";
import * as TabsPrimitive from "@radix-ui/react-tabs";

import { cn } from "@/lib/utils";

function Tabs({ className, ...props }: React.ComponentProps<typeof TabsPrimitive.Root>) {
  return <TabsPrimitive.Root data-slot="tabs" className={cn("flex flex-col gap-1", className)} {...props} />;
}

function TabsList({ className, ...props }: React.ComponentProps<typeof TabsPrimitive.List>) {
  return (
    <TabsPrimitive.List
      data-slot="tabs-list"
      className={cn(
        "bg-surface text-text-dim inline-flex h-9 w-fit items-center justify-center",
        className
      )}
      {...props}
    />
  );
}

function TabsTrigger({ className, ...props }: React.ComponentProps<typeof TabsPrimitive.Trigger>) {
  return (
    <TabsPrimitive.Trigger
      data-slot="tabs-trigger"
      style={{ borderLeft: "none", borderRight: "none", borderTop: "none" }}
      className={cn(
        "inline-flex h-full flex-1 items-center justify-center gap-1.5 border-b-2 border-b-transparent px-2 py-2 text-sm whitespace-nowrap transition-colors duration-150 disabled:pointer-events-none disabled:opacity-50",
        "data-[state=active]:border-b-brand data-[state=active]:text-text",
        "focus-visible:border-ring focus-visible:ring-ring/50 focus-visible:outline-ring",
        className
      )}
      {...props}
    />
  );
}

function TabsContent({ className, ...props }: React.ComponentProps<typeof TabsPrimitive.Content>) {
  return <TabsPrimitive.Content data-slot="tabs-content" className={cn("flex-1 outline-none", className)} {...props} />;
}

export { Tabs, TabsList, TabsTrigger, TabsContent };
