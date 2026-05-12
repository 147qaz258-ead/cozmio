import BlogVolumeClient from "./BlogVolumeClient";

// Required for static export: pre-generate shell pages for volume numbers
export function generateStaticParams() {
  return Array.from({ length: 20 }, (_, i) => ({ slug: String(i + 1) }));
}

export default async function BlogVolumePage({ params }: { params: Promise<{ slug: string }> }) {
  const { slug } = await params;
  return <BlogVolumeClient volNumber={slug} />;
}
