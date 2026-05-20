"use client";

import { Suspense } from "react";
import { useRouter } from "next/navigation";
import { TaskSubmitForm } from "@/components/use/TaskSubmitForm";

function NewTaskContent() {
  const router = useRouter();

  return (
    <div className="max-w-3xl mx-auto py-12 px-6">
      <TaskSubmitForm
        onSuccess={() => router.push("/use/tasks")}
        onCancel={() => router.push("/use/tasks")}
      />
    </div>
  );
}

export default function NewTaskPage() {
  return (
    <Suspense fallback={
      <div className="max-w-3xl mx-auto py-12 px-6">
        <div className="bg-white rounded-lg shadow p-6">
          <p className="text-sm text-[#6b6259]">正在加载...</p>
        </div>
      </div>
    }>
      <NewTaskContent />
    </Suspense>
  );
}
