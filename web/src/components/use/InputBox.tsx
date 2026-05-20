"use client";

import { useState, useRef, useEffect } from "react";
import { Send, Paperclip } from "lucide-react";
import { createTask } from "@/lib/api";
import { useUser } from "@/context/UserContext";

export function InputBox() {
  const { user } = useUser();
  const [value, setValue] = useState("");
  const textareaRef = useRef<HTMLTextAreaElement>(null);

  // Auto-resize textarea
  useEffect(() => {
    const textarea = textareaRef.current;
    if (textarea) {
      textarea.style.height = "24px";
      textarea.style.height = `${Math.min(textarea.scrollHeight, 120)}px`;
    }
  }, [value]);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!value.trim()) return;
    if (!user) {
      // Not logged in: redirect to login with current page as redirect target
      const currentPath = typeof window !== "undefined" ? window.location.pathname : "/use";
      window.location.href = `/use/login?redirect=${encodeURIComponent(currentPath)}`;
      return;
    }
    
    try {
      const result = await createTask({
        title: value.slice(0, 30) + (value.length > 30 ? "..." : ""),
        prompt: value,
      });
      console.log("Task Created:", result);
      setValue("");
      // Redirect to tasks list or task detail if backend provides id
      window.location.href = `/use/tasks`;
    } catch (err: any) {
      console.error("Failed to create task:", err);
      alert(`提交任务失败: ${err.message || "请检查后端连接"}`);
    }
  };

  return (
    <div className="use-input-area">
      <form onSubmit={handleSubmit} className="use-input-wrapper">
        <button type="button" className="p-1 text-[#a1a1aa] hover:text-[#1a1612] transition-colors">
          <Paperclip className="h-5 w-5" />
        </button>
        <textarea
          ref={textareaRef}
          value={value}
          onChange={(e) => setValue(e.target.value)}
          placeholder="给 Agent 下达指令..."
          rows={1}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              handleSubmit(e);
            }
          }}
        />
        <button 
          type="submit" 
          disabled={!value.trim()} 
          className="use-input-send"
          title="发送指令"
        >
          <Send className="h-4 w-4" />
        </button>
      </form>
      <p className="use-input-hint">
        Cozmio 可以产生错误。请核查重要信息。
      </p>
    </div>
  );
}
