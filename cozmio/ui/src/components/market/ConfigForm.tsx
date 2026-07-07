/**
 * ConfigForm — Schema-driven configuration form for integrations.
 *
 * Renders the appropriate input for each ConfigField type defined
 * in the integration manifest's config_schema.
 */

import type { ReactElement } from "react";
import { useState } from "react";
import type { ConfigField } from "@/hooks/useIntegrationStatus";

interface ConfigFormProps {
  fields: ConfigField[];
  onSubmit: (values: Record<string, string>) => void;
  onCancel: () => void;
}

export function ConfigForm({ fields, onSubmit, onCancel }: ConfigFormProps): ReactElement {
  const [values, setValues] = useState<Record<string, string>>({});

  const handleChange = (key: string, value: string) => {
    setValues((prev) => ({ ...prev, [key]: value }));
  };

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    onSubmit(values);
  };

  return (
    <form onSubmit={handleSubmit} className="space-y-4">
      {fields.map((field) => (
        <div key={field.key} className="space-y-1">
          <label className="block text-sm font-medium text-fg">
            {field.label}
            {field.required && <span className="ml-1 text-red-500">*</span>}
          </label>
          {field.field_type === "boolean" ? (
            <select
              value={values[field.key] || "false"}
              onChange={(e) => handleChange(field.key, e.target.value)}
              className="w-full rounded-lg border border-border bg-surface px-3 py-2 text-sm text-fg"
            >
              <option value="true">是</option>
              <option value="false">否</option>
            </select>
          ) : (
            <input
              type={field.field_type === "password" ? "password" : field.field_type === "url" ? "url" : field.field_type === "number" ? "number" : "text"}
              value={values[field.key] || ""}
              onChange={(e) => handleChange(field.key, e.target.value)}
              placeholder={field.placeholder}
              required={field.required}
              className="w-full rounded-lg border border-border bg-surface px-3 py-2 text-sm text-fg placeholder:text-fg-muted"
            />
          )}
        </div>
      ))}
      <div className="flex justify-end gap-2 pt-2">
        <button
          type="button"
          onClick={onCancel}
          className="rounded-lg border border-border px-4 py-2 text-sm font-medium text-fg-secondary hover:bg-warm-200"
        >
          取消
        </button>
        <button
          type="submit"
          className="rounded-lg bg-primary px-4 py-2 text-sm font-medium text-white hover:bg-primary/90"
        >
          保存
        </button>
      </div>
    </form>
  );
}
