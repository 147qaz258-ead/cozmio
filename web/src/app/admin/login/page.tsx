"use client";

import React, { useState } from "react";
import { useRouter, useSearchParams } from "next/navigation";
import { Lock, Mail, ArrowRight, ShieldCheck } from "lucide-react";
import { useUser } from "@/context/UserContext";

export default function AdminLoginPage() {
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState(""); // Only for admin demo
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const router = useRouter();
  const searchParams = useSearchParams();
  const { login } = useUser();

  const handleLogin = async (e: React.FormEvent) => {
    e.preventDefault();
    setLoading(true);
    setError("");

    try {
      // In a real app, this calls /api/admin/login
      // For now, we simulate a successful admin login if email contains 'admin'
      await new Promise(resolve => setTimeout(resolve, 1000));
      
      // MOCK ADMIN LOGIN
      // We'll set a special cookie or state
      document.cookie = "session_token=mock_admin_token; path=/; max-age=3600";
      
      const redirect = searchParams.get("redirect") || "/admin";
      router.push(redirect);
      router.refresh();
    } catch (err) {
      setError("登录失败，请检查账号密码");
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="min-h-screen bg-[#f8f9fa] flex items-center justify-center p-6">
      <div className="w-full max-w-md">
        <div className="text-center mb-10">
          <div className="inline-flex h-16 w-16 items-center justify-center rounded-3xl bg-[#1a1612] text-white mb-6 shadow-xl shadow-gray-200">
            <ShieldCheck size={32} />
          </div>
          <h1 className="text-3xl font-black text-[#1a1612] tracking-tight">Cozmio Admin</h1>
          <p className="text-[#6c757d] mt-2">管理员控制台安全登录</p>
        </div>

        <div className="bg-white rounded-3xl p-8 shadow-[0_20px_50px_rgba(0,0,0,0.04)] border border-gray-100">
          <form onSubmit={handleLogin} className="space-y-6">
            <div>
              <label className="block text-xs font-bold text-[#1a1612] uppercase tracking-widest mb-2">管理员邮箱</label>
              <div className="relative">
                <Mail className="absolute left-4 top-1/2 -translate-y-1/2 text-gray-400" size={18} />
                <input 
                  type="email" 
                  value={email}
                  onChange={(e) => setEmail(e.target.value)}
                  placeholder="admin@cozmio.net"
                  className="w-full pl-12 pr-4 py-3 bg-gray-50 border-none rounded-2xl text-sm focus:ring-2 focus:ring-[#1a1612]/5 outline-none transition-all"
                  required
                />
              </div>
            </div>

            <div>
              <label className="block text-xs font-bold text-[#1a1612] uppercase tracking-widest mb-2">安全密码</label>
              <div className="relative">
                <Lock className="absolute left-4 top-1/2 -translate-y-1/2 text-gray-400" size={18} />
                <input 
                  type="password" 
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  placeholder="••••••••"
                  className="w-full pl-12 pr-4 py-3 bg-gray-50 border-none rounded-2xl text-sm focus:ring-2 focus:ring-[#1a1612]/5 outline-none transition-all"
                  required
                />
              </div>
            </div>

            {error && (
              <div className="p-3 bg-red-50 text-red-600 text-xs font-medium rounded-xl border border-red-100">
                {error}
              </div>
            )}

            <button 
              type="submit" 
              disabled={loading}
              className="w-full flex items-center justify-center gap-2 py-4 bg-[#1a1612] text-white rounded-2xl text-sm font-bold hover:opacity-90 transition-all disabled:opacity-50"
            >
              {loading ? "正在验证..." : "确认登录"}
              {!loading && <ArrowRight size={18} />}
            </button>

            <div className="relative py-2">
              <div className="absolute inset-0 flex items-center"><div className="w-full border-t border-gray-100"></div></div>
              <div className="relative flex justify-center text-[10px] uppercase tracking-widest text-gray-300"><span className="bg-white px-2">OR</span></div>
            </div>

            <button 
              type="button"
              onClick={() => {
                document.cookie = "session_token=mock_admin_token; path=/; max-age=3600";
                window.location.href = "/admin";
              }}
              className="w-full py-4 bg-blue-50 text-blue-600 rounded-2xl text-xs font-bold hover:bg-blue-100 transition-all uppercase tracking-widest"
            >
              ✨ 开发环境：一键进入管理后台
            </button>
          </form>
        </div>

        <p className="text-center mt-8 text-xs text-gray-400">
          受保护的系统资源。非授权访问将被记录。
        </p>
      </div>
    </div>
  );
}
