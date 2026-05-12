"use client";

import { useEffect, useState } from "react";
import { adminGetAgents, adminUpdateAgent } from "@/lib/api";
import { ShieldCheck, ShieldAlert, Edit3, Save, X, RefreshCw } from "lucide-react";

export default function AdminAgentsPage() {
  const [agents, setAgents] = useState<any[]>([]);
  const [loading, setLoading] = useState(true);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editForm, setEditForm] = useState<any>({});

  useEffect(() => {
    fetchAgents();
  }, []);

  const fetchAgents = async () => {
    setLoading(true);
    try {
      const data = await adminGetAgents();
      setAgents(data);
    } catch (err) {
      console.error("Failed to fetch agents:", err);
    } finally {
      setLoading(false);
    }
  };

  const handleToggleStatus = async (id: string, currentStatus: boolean) => {
    try {
      await adminUpdateAgent(id, { connected: !currentStatus });
      setAgents(agents.map(a => a.id === id ? { ...a, connected: !currentStatus } : a));
    } catch (err) {
      alert("更新失败");
    }
  };

  return (
    <div className="space-y-6">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-2xl font-bold text-[#1a1612]">Agent 资源管理</h1>
          <p className="text-[#6c757d] text-sm mt-1">管理系统内置及用户贡献的 Agent 节点</p>
        </div>
        <button onClick={fetchAgents} className="use-topbar-btn flex items-center gap-2">
          <RefreshCw className={`h-4 w-4 ${loading ? "animate-spin" : ""}`} />
          同步状态
        </button>
      </div>

      <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-6">
        {loading ? (
          [...Array(3)].map((_, i) => (
            <div key={i} className="h-48 bg-white border border-[#e9ecef] rounded-2xl animate-pulse" />
          ))
        ) : agents.map((agent) => (
          <div key={agent.id} className="bg-white p-6 rounded-2xl border border-[#e9ecef] shadow-sm flex flex-col justify-between">
            <div>
              <div className="flex items-start justify-between mb-4">
                <div className="h-12 w-12 rounded-xl bg-[#f8f9fa] flex items-center justify-center text-2xl">
                  {agent.icon || "🤖"}
                </div>
                <span className={`px-2 py-1 rounded-md text-[10px] font-bold uppercase ${
                  agent.connected ? "bg-green-50 text-green-600" : "bg-red-50 text-red-600"
                }`}>
                  {agent.connected ? "Active" : "Offline"}
                </span>
              </div>
              <h3 className="font-bold text-[#1a1612]">{agent.name}</h3>
              <p className="text-xs text-[#6c757d] mt-1 line-clamp-2">{agent.description}</p>
              
              <div className="mt-4 flex gap-1.5 flex-wrap">
                {agent.categories?.map((c: string) => (
                  <span key={c} className="bg-[#f1f3f5] text-[#495057] px-2 py-0.5 rounded text-[10px]">{c}</span>
                ))}
              </div>
            </div>

            <div className="mt-6 pt-4 border-t border-[#f1f3f5] flex items-center justify-between">
              <span className="text-[10px] text-[#adb5bd]">ID: {agent.id}</span>
              <div className="flex gap-2">
                <button 
                  onClick={() => handleToggleStatus(agent.id, agent.connected)}
                  className={`p-2 rounded-lg transition ${
                    agent.connected ? "hover:bg-red-50 text-red-500" : "hover:bg-green-50 text-green-500"
                  }`}
                  title={agent.connected ? "下线" : "上线"}
                >
                  {agent.connected ? <ShieldAlert className="h-4 w-4" /> : <ShieldCheck className="h-4 w-4" />}
                </button>
                <button className="p-2 hover:bg-[#f1f3f5] rounded-lg text-[#6c757d] transition">
                  <Edit3 className="h-4 w-4" />
                </button>
              </div>
            </div>
          </div>
        ))}

        {!loading && agents.length === 0 && (
          <div className="col-span-full py-20 text-center bg-white rounded-2xl border border-dashed border-[#e9ecef]">
            <p className="text-[#adb5bd] text-sm">暂无 Agent 数据，请检查后端 API 是否返回了数据</p>
          </div>
        )}
      </div>
    </div>
  );
}
