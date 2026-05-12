import VolumeEditorClient from "./VolumeEditorClient";

export function generateStaticParams() {
  return [{ id: "placeholder" }];
}

export default async function VolumeEditorPage({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  return <VolumeEditorClient volumeId={id} />;
}
