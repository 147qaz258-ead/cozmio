import { CozBadge, CozButton, CozCard, CozSection } from "./Primitives";
import type { JournalEntry } from "@/lib/journal";

/* ──────────────────────────────────────────────────────────────
   DailyJournalStrip — horizontal strip below the hero
   ────────────────────────────────────────────────────────────── */

interface DailyJournalStripProps {
  readonly entry: JournalEntry | null;
}

function DayBadge({ day, date }: { readonly day: number; readonly date: string }) {
  return (
    <CozBadge>
      Day {day} &middot; {date}
    </CozBadge>
  );
}

export function DailyJournalStrip({ entry }: DailyJournalStripProps) {
  if (entry === null) {
    return (
      <CozSection className="mt-8">
        <CozCard className="flex flex-col items-start gap-5 p-8 sm:flex-row sm:items-center sm:justify-between">
          <div className="flex flex-col gap-3">
            <p className="text-lg font-bold text-[#151515]">
              今日日记尚在路上
            </p>
            <p className="text-sm text-[#625b54]">
              新一天的构建日志即将更新，先点个感兴趣？
            </p>
          </div>
          <div className="flex gap-3">
            <CozButton href="/use/cozmio/interest">
              感兴趣 +1
            </CozButton>
          </div>
        </CozCard>
      </CozSection>
    );
  }

  return (
    <CozSection className="mt-8">
      <CozCard className="flex flex-col gap-5 p-8 sm:flex-row sm:items-center sm:justify-between">
        <div className="flex flex-col gap-3">
          <DayBadge day={entry.day} date={entry.date} />
          <h3 className="text-lg font-bold text-[#151515]">
            {entry.title}
          </h3>
          <p className="text-sm leading-7 text-[#625b54]">
            {entry.summary}
          </p>
        </div>
        <div className="flex gap-3">
          <CozButton href="/use/cozmio/journal/">
            看日志
          </CozButton>
          <CozButton href="/use/cozmio/interest/" variant="light">
            感兴趣 +1
          </CozButton>
        </div>
      </CozCard>
    </CozSection>
  );
}
