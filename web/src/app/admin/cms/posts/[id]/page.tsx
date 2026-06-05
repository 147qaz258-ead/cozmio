import PostEditorClient from "./PostEditorClient";

export function generateStaticParams() {
  return [{ id: "placeholder" }];
}

export default async function BlogPostEditorPage({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  return <PostEditorClient postId={id} />;
}
