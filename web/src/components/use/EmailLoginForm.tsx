"use client";

import { useState } from "react";
import { sendCode, verifyCode } from "@/lib/api";

interface Props {
  onSuccess: () => void;
}

export function EmailLoginForm({ onSuccess }: Props) {
  const [step, setStep] = useState<"email" | "code">("email");
  const [email, setEmail] = useState("");
  const [code, setCode] = useState("");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleEmailSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setLoading(true);
    setError(null);
    try {
      await sendCode(email);
      setStep("code");
    } catch (err: any) {
      setError(err.message);
    } finally {
      setLoading(false);
    }
  };

  const handleCodeSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setLoading(true);
    setError(null);
    try {
      await verifyCode(email, code);
      onSuccess();
    } catch (err: any) {
      setError(err.message);
    } finally {
      setLoading(false);
    }
  };

  return (
    <form onSubmit={step === "email" ? handleEmailSubmit : handleCodeSubmit} className="space-y-4">
      {step === "email" ? (
        <div className="space-y-4">
          <input
            id="login-email"
            name="email"
            type="email"
            value={email}
            onChange={e => setEmail(e.target.value)}
            placeholder="输入邮箱地址"
            className="h-[50px] w-full border border-[var(--coz-border)] bg-[var(--coz-bg)] px-4 text-[15px] font-medium text-[var(--coz-fg)] outline-none transition focus:border-[var(--coz-border-strong)]"
            autoComplete="email"
            required
          />
          <button
            type="submit"
            disabled={loading}
            className="inline-flex h-[50px] w-full items-center justify-center bg-[var(--coz-fg)] px-5 text-sm font-semibold text-[var(--coz-bg)] transition hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-50"
          >
            {loading ? "发送中..." : "继续"}
          </button>
        </div>
      ) : (
        <div className="space-y-4">
          <p className="text-sm font-medium text-[var(--coz-muted)]">请查收邮件中的验证码</p>
          <input
            id="login-code"
            name="code"
            type="text"
            value={code}
            onChange={e => setCode(e.target.value)}
            placeholder="000000"
            className="h-16 w-full border border-[var(--coz-border)] bg-[var(--coz-bg)] px-4 text-center text-2xl font-semibold tracking-[0.35em] text-[var(--coz-fg)] outline-none transition focus:border-[var(--coz-border-strong)]"
            maxLength={6}
            autoComplete="one-time-code"
            inputMode="numeric"
            required
          />
          <button
            type="submit"
            disabled={loading}
            className="inline-flex h-[50px] w-full items-center justify-center bg-[var(--coz-fg)] px-5 text-sm font-semibold text-[var(--coz-bg)] transition hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-50"
          >
            {loading ? "验证中..." : "确认"}
          </button>
          <button
            type="button"
            onClick={() => setStep("email")}
            className="w-full border border-[var(--coz-border)] px-4 py-3 text-sm font-semibold text-[var(--coz-muted)] transition hover:border-[var(--coz-border-strong)] hover:text-[var(--coz-fg)]"
          >
            使用其他邮箱
          </button>
        </div>
      )}
      {error && <p className="border border-red-200 bg-red-50 px-4 py-3 text-sm font-semibold text-red-700">{error}</p>}
    </form>
  );
}
