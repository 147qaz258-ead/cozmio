import PostDetailClient from "./PostDetailClient";

export async function generateStaticParams() {
  // During build, use localhost; NEXT_PUBLIC_* are for client runtime
  const apiUrl = process.env.CMS_API_URL || "http://localhost:3001/api";
  try {
    const res = await fetch(`${apiUrl}/cms/posts`, { cache: "no-store" });
    const json = await res.json();
    if (json.ok && Array.isArray(json.data)) {
      return json.data.map((post: { slug: string }) => ({ slug: post.slug }));
    }
  } catch {
    console.warn("Failed to fetch posts for static generation, falling back to placeholder");
  }
  return [{ slug: "placeholder" }];
}

export default async function BlogPostPage({ params }: { params: Promise<{ slug: string }> }) {
  const { slug } = await params;
  return <PostDetailClient slug={slug} />;
}
