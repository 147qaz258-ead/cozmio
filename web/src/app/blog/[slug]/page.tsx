import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { getPostBySlug, getPostSlugs, getAllPosts } from "@/lib/blog";
import { ReadingProgress } from "@/components/blog/ReadingProgress";
import { ArticleTOC } from "@/components/blog/ArticleTOC";
import { ArticleReader } from "@/components/blog/ArticleReader";

const oldBrandName = ["Pulse", "claw"].join("");
const normalizeBrand = (text: string) => text.split(oldBrandName).join("Cozmio");

// ---------------------------------------------------------------------------
// Static params
// ---------------------------------------------------------------------------

export function generateStaticParams() {
  return getPostSlugs().map((slug) => ({ slug }));
}

// ---------------------------------------------------------------------------
// Metadata
// ---------------------------------------------------------------------------

export async function generateMetadata({
  params,
}: {
  params: Promise<{ slug: string }>;
}): Promise<Metadata> {
  const { slug } = await params;
  const post = await getPostBySlug(slug);
  if (!post) return {};

  return {
    title: `${normalizeBrand(post.title)} - Cozmio Blog`,
    description: post.excerpt || normalizeBrand(post.title),
    alternates: { canonical: `/blog/${slug}` },
  };
}

// ---------------------------------------------------------------------------
// Page
// ---------------------------------------------------------------------------

export default async function BlogArticlePage({
  params,
}: {
  params: Promise<{ slug: string }>;
}) {
  const { slug } = await params;
  const post = await getPostBySlug(slug);
  if (!post) notFound();

  // Find next post (the one published just before this one, i.e. older)
  const allPosts = getAllPosts();
  const currentIndex = allPosts.findIndex((p) => p.slug === slug);
  const nextPostMeta =
    currentIndex >= 0 && currentIndex < allPosts.length - 1
      ? allPosts[currentIndex + 1]
      : null;

  const nextPost = nextPostMeta
    ? {
        slug: nextPostMeta.slug,
        title: nextPostMeta.title,
        excerpt: nextPostMeta.excerpt,
      }
    : null;

  return (
    <div className="article-page">
      <ReadingProgress />

      <div className="article-layout">
        <ArticleReader post={post} nextPost={nextPost} />

        <ArticleTOC
          headings={post.headings}
          date={post.date}
          readingTime={post.readingTime}
          tags={post.tags}
        />
      </div>
    </div>
  );
}
