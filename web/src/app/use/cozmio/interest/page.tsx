"use client";

import { useState, useEffect, useCallback } from "react";
import { CozPageShell } from "@/components/cozmio/Shell";
import { CozBadge, CozButton, CozCard, CozSection } from "@/components/cozmio/Primitives";

/* ──────────────────────────────────────────────────────────────
   /use/cozmio/interest — public interest-signup page
   ────────────────────────────────────────────────────────────── */

const API_BASE = process.env.NEXT_PUBLIC_API_BASE_URL || "http://localhost:3001/api";
const LOCALSTORAGE_KEY = "cozmio_interest_clicked";
const EMAIL_REGEX = /^[^@\s]+@[^@\s]+\.[^@\s]+$/;
const POLL_INTERVAL_MS = 30_000;

function readLocalStorage(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    // Incognito or storage disabled
    return null;
  }
}

function writeLocalStorage(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Incognito or storage disabled — silent fail
  }
}

export default function InterestPage() {
  const [count, setCount] = useState<number | null>(null);
  const [email, setEmail] = useState("");
  const [emailError, setEmailError] = useState<string | null>(null);
  const [submitted, setSubmitted] = useState(false);
  const [alreadyClicked, setAlreadyClicked] = useState(false);

  // Check localStorage on mount
  useEffect(() => {
    const stored = readLocalStorage(LOCALSTORAGE_KEY);
    if (stored !== null) {
      setAlreadyClicked(true);
    }
  }, []);

  // Poll count every 30s
  const fetchCount = useCallback(async () => {
    if (typeof document !== "undefined" && document.visibilityState === "hidden") {
      return;
    }
    try {
      const res = await fetch(`${API_BASE}/interest/stats`, {
        signal: AbortSignal.timeout(5000),
      });
      if (!res.ok) {
        setCount(null);
        return;
      }
      const json = (await res.json()) as { ok?: boolean; data?: { total?: number } };
      const total = json.data?.total;
      if (typeof total === "number") {
        setCount(total);
      }
    } catch {
      setCount(null);
    }
  }, []);

  useEffect(() => {
    void fetchCount();
    const interval = setInterval(() => void fetchCount(), POLL_INTERVAL_MS);
    return () => clearInterval(interval);
  }, [fetchCount]);

  // Handle "+1" click
  const handleInterestClick = async () => {
    if (alreadyClicked) {
      return;
    }
    // Optimistic update
    setCount((prev) => (prev !== null ? prev + 1 : prev));
    setAlreadyClicked(true);
    writeLocalStorage(LOCALSTORAGE_KEY, "1");

    try {
      await fetch(`${API_BASE}/interest/click`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        signal: AbortSignal.timeout(5000),
      });
    } catch {
      // Already optimistically updated, just continue
    }
  };

  // Handle email submit
  const handleEmailSubmit = async () => {
    if (!EMAIL_REGEX.test(email)) {
      setEmailError("看起来不是邮箱");
      return;
    }
    setEmailError(null);
    setSubmitted(true);

    try {
      await fetch(`${API_BASE}/interest/click`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ email }),
        signal: AbortSignal.timeout(5000),
      });
    } catch {
      // Submitted locally, network failure is non-critical
    }
  };

  return (
    <CozPageShell>
      <CozSection className="pt-20 pb-8">
        <h1 className="text-4xl font-black tracking-tight text-[#151515]">
          感兴趣？
        </h1>
        <p className="mt-4 text-base leading-8 text-[#625b54]">
          让我们知道你在关注。每一点兴趣都是我们继续构建的动力。
        </p>
      </CozSection>

      <CozSection className="pb-20">
        <CozCard className="p-8">
          {/* Count display */}
          <div className="mb-8">
            <CozBadge>
              {count !== null ? `${count} 人感兴趣` : "— 人感兴趣"}
            </CozBadge>
          </div>

          {/* +1 button */}
          <div className="mb-8">
            {alreadyClicked ? (
              <p className="text-sm font-semibold text-[#625b54]">
                你已经表态过了
              </p>
            ) : (
              <CozButton type="button" onClick={handleInterestClick}>
                感兴趣 +1
              </CozButton>
            )}
          </div>

          {/* Email form */}
          {submitted ? (
            <p className="text-sm font-semibold text-[#31a64a]">
              谢谢！我们会用邮箱联系你。
            </p>
          ) : (
            <div className="flex flex-col gap-3 sm:flex-row sm:items-start">
              <div className="flex flex-col gap-1">
                <div className="flex h-12 items-center rounded-2xl border border-[#1a1612]/10 bg-white/60 px-4">
                  <input
                    type="text"
                    value={email}
                    onChange={(e) => {
                      setEmail(e.target.value);
                      setEmailError(null);
                    }}
                    placeholder="留下你的邮箱"
                    className="min-w-0 w-64 bg-transparent text-sm outline-none placeholder:text-[#aaa]"
                  />
                </div>
                {emailError && (
                  <p className="text-xs text-red-500">{emailError}</p>
                )}
              </div>
              <CozButton type="button" onClick={handleEmailSubmit} variant="light">
                提交
              </CozButton>
            </div>
          )}
        </CozCard>
      </CozSection>
    </CozPageShell>
  );
}
