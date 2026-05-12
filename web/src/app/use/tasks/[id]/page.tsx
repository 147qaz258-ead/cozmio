import TaskDetailClient from "./TaskDetailClient";

export function generateStaticParams() {
  return [{ id: "placeholder" }];
}

export default async function TaskDetailPage({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  return <TaskDetailClient taskId={id} />;
}