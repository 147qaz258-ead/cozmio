"use client";

import { Suspense } from "react";
import { useSearchParams } from "next/navigation";
import TaskDetailClient from "@/components/use/TaskDetailClient";

function TaskDetailByQuery() {
  const params = useSearchParams();
  const id = params.get("id") ?? "";

  if (!id) {
    return (
      <div className="rounded-xl border border-[#e5e5e5] bg-white p-8 text-center text-sm text-[#6b6259]">
        缺少任务 ID，请从任务列表重新进入。
      </div>
    );
  }

  return <TaskDetailClient id={id} />;
}

export default function TaskDetailPage() {
  return (
    <Suspense
      fallback={
        <div className="rounded-xl border border-[#e5e5e5] bg-white p-8 text-center text-sm text-[#6b6259]">
          正在加载任务...
        </div>
      }
    >
      <TaskDetailByQuery />
    </Suspense>
  );
}
