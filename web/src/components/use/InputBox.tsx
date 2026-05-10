"use client";

import { useState } from "react";
import { Send } from "lucide-react";

export function InputBox() {
  const [value, setValue] = useState("");

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!value.trim()) return;
    // Pure UI — no API call yet
    setValue("");
  };

  return (
    <form
      onSubmit={handleSubmit}
      className="shrink-0 border-t border-[#f0ece6] bg-white px-6 py-4"
    >
      <div className="mx-auto flex max-w-3xl items-end gap-3">
        <textarea
          value={value}
          onChange={(e) => setValue(e.target.value)}
          placeholder="描述你的任务..."
          rows={1}
          className="min-h-[40px] max-h-[120px] flex-1 resize-none rounded-lg border border-[#e5e5e5] bg-white px-4 py-2.5 text-sm text-[#1a1612] outline-none placeholder:text-[#a09888] focus:border-[#d4d4d4]"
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
          className="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg bg-[#1a1612] text-white transition hover:bg-[#2a2521] disabled:cursor-not-allowed disabled:opacity-40"
        >
          <Send className="h-4 w-4" />
        </button>
      </div>
    </form>
  );
}
