"use client";

import { ReactNode } from "react";
import { ChevronRight } from "lucide-react";

interface TopbarProps {
  title: string;
  breadcrumb?: string;
  actions?: ReactNode;
}

export function Topbar({ title, breadcrumb, actions }: TopbarProps) {
  return (
    <header className="use-topbar">
      <div className="use-topbar-breadcrumb">
        {breadcrumb && (
          <>
            <span>{breadcrumb}</span>
            <ChevronRight className="h-3 w-3" />
          </>
        )}
        <span className="current">{title}</span>
      </div>
      <div className="flex items-center gap-2">
        {actions}
      </div>
    </header>
  );
}
