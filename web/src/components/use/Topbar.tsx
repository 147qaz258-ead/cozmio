"use client";

import { ReactNode } from "react";

interface Props {
  title: string;
  actions?: ReactNode;
}

export function Topbar({ title, actions }: Props) {
  return (
    <header className="flex h-12 shrink-0 items-center justify-between border-b border-[#f0ece6] bg-white px-6 pl-16 lg:pl-6">
      <h1 className="text-sm font-semibold text-[#1a1612]">{title}</h1>
      {actions && <div className="flex items-center gap-2">{actions}</div>}
    </header>
  );
}
