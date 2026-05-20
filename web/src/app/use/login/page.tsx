"use client";

import { useRouter, useSearchParams } from "next/navigation";
import { useEffect, Suspense } from "react";
import { EmailLoginForm } from "@/components/use/EmailLoginForm";
import { useUser } from "@/context/UserContext";
import Link from "next/link";

function LoginContent() {
  const router = useRouter();
  const searchParams = useSearchParams();
  const { user, loading } = useUser();
  const redirect = searchParams.get("redirect") || "/use";

  useEffect(() => {
    if (!loading && user) {
      router.push(redirect);
    }
  }, [user, loading, redirect, router]);

  const handleSuccess = async () => {
    // verifyCode sets the cookie; reload to let UserContext re-fetch
    window.location.href = redirect;
  };

  if (loading) {
    return (
      <div className="flex h-screen w-full items-center justify-center bg-white">
        <div className="h-8 w-8 animate-spin rounded-full border-4 border-[#1a1612] border-t-transparent"></div>
      </div>
    );
  }

  return (
    <div className="min-h-screen w-full flex items-center justify-center bg-gradient-to-b from-white to-[#f5f4f2] px-4">
      <div className="w-full max-w-md bg-white border border-[rgba(0,0,0,0.05)] rounded-3xl p-8 shadow-xl">
        <div className="text-center mb-8">
          <Link href="/" className="text-2xl font-bold text-[#1a1612]">Cozmio</Link>
          <p className="mt-3 text-sm text-[#6b6259]">登录后开始使用 Agent</p>
        </div>

        <EmailLoginForm onSuccess={handleSuccess} />

        <p className="mt-6 text-xs text-center text-[#a1a1aa]">
          首次登录将自动创建账户
        </p>

        <div className="mt-4 text-center">
          <Link href="/use" className="text-xs text-[#6b6259] hover:text-[#1a1612] underline">
            先看看再说
          </Link>
        </div>
      </div>
    </div>
  );
}

export default function LoginPage() {
  return (
    <Suspense fallback={null}>
      <LoginContent />
    </Suspense>
  );
}
