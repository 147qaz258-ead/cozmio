import PostDetailClient from "./PostDetailClient";

export function generateStaticParams() {
  return [{ slug: "placeholder" }];
}

export default async function BlogPostPage({ params }: { params: Promise<{ slug: string }> }) {
  const { slug } = await params;
  return <PostDetailClient slug={slug} />;
}
