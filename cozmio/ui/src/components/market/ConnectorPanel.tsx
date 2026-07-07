/**
 * ConnectorPanel — Connector tab in the marketplace.
 *
 * Shows all registered integrations grouped by status:
 * active, unconfigured/inactive, and error.
 */

import type { ReactElement } from "react";
import { Plug } from "lucide-react";
import { useIntegrationStatus } from "@/hooks/useIntegrationStatus";
import { IntegrationCard } from "./IntegrationCard";

export function ConnectorPanel(): ReactElement {
  const { integrations, activate, deactivate, configure } = useIntegrationStatus();

  // Group by status
  const active = integrations.filter((i) => i.state.status === "active");
  const unconfigured = integrations.filter((i) => i.state.status === "unconfigured" || i.state.status === "inactive");
  const errors = integrations.filter((i) => typeof i.state.status === "object" && "error" in i.state.status);

  if (integrations.length === 0) {
    return (
      <div className="flex flex-col items-center py-16 text-center">
        <div className="mb-4 flex h-16 w-16 items-center justify-center rounded-full bg-warm-100">
          <Plug className="h-8 w-8 text-primary" />
        </div>
        <h3 className="text-lg font-semibold text-fg">连接器</h3>
        <p className="mt-2 text-sm text-fg-secondary">
          暂无已注册的集成。后端启动后将自动加载。
        </p>
      </div>
    );
  }

  return (
    <div className="space-y-6">
      {active.length > 0 && (
        <section>
          <h2 className="mb-3 text-sm font-semibold text-fg">已激活 ({active.length})</h2>
          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
            {active.map((info) => (
              <IntegrationCard key={info.manifest.name} info={info} onActivate={activate} onDeactivate={deactivate} onConfigure={configure} />
            ))}
          </div>
        </section>
      )}

      {unconfigured.length > 0 && (
        <section>
          <h2 className="mb-3 text-sm font-semibold text-fg">未配置 ({unconfigured.length})</h2>
          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
            {unconfigured.map((info) => (
              <IntegrationCard key={info.manifest.name} info={info} onActivate={activate} onDeactivate={deactivate} onConfigure={configure} />
            ))}
          </div>
        </section>
      )}

      {errors.length > 0 && (
        <section>
          <h2 className="mb-3 text-sm font-semibold text-danger">错误 ({errors.length})</h2>
          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
            {errors.map((info) => (
              <IntegrationCard key={info.manifest.name} info={info} onActivate={activate} onDeactivate={deactivate} onConfigure={configure} />
            ))}
          </div>
        </section>
      )}
    </div>
  );
}
