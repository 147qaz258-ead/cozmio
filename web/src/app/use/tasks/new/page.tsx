"use client";

import { useRouter } from "next/navigation";
import { TaskSubmitForm } from "@/components/use/TaskSubmitForm";

export default function NewTaskPage() {
  const router = useRouter();

  return (
    <div>
      <TaskSubmitForm
        onSuccess={() => router.push("/use/tasks")}
        onCancel={() => router.push("/use/tasks")}
      />
    </div>
  );
}
