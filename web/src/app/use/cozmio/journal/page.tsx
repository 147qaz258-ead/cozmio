import { loadAllEntries } from "@/lib/journal";
import { JournalCard } from "@/components/cozmio/JournalCard";
import { CozPageShell } from "@/components/cozmio/Shell";
import { CozSection } from "@/components/cozmio/Primitives";

/* ──────────────────────────────────────────────────────────────
   /use/cozmio/journal — public build-in-public journal feed
   ────────────────────────────────────────────────────────────── */

export default function JournalPage() {
  const entries = loadAllEntries();

  return (
    <CozPageShell>
      <CozSection className="pt-20 pb-8">
        <h1 className="text-4xl font-black tracking-tight text-[#151515]">
          Build in Public 日志
        </h1>
        <p className="mt-4 text-base leading-8 text-[#625b54]">
          每天的构建进展，实时更新。
        </p>
      </CozSection>

      {entries.length === 0 ? (
        <CozSection className="pb-20">
          <p className="text-sm text-[#9b958e]">暂无日志条目。</p>
        </CozSection>
      ) : (
        <div className="flex flex-col gap-6 pb-20">
          {[...entries]
            .sort((a, b) => b.day - a.day)
            .map((entry) => (
              <JournalCard key={entry.day} entry={entry} />
            ))}
        </div>
      )}
    </CozPageShell>
  );
}
