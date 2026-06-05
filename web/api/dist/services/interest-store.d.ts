interface InterestRow {
    ts: number;
    email?: string;
    ip_hash: string;
    ua: string;
    ref?: string;
}
interface Stats {
    total: number;
    with_email: number;
    today_total: number;
    today_email: number;
    last24h_total?: number;
    trend7d?: Array<{
        date: string;
        clicks: number;
        emails: number;
    }>;
}
export declare function hashIp(ip: string): string;
export declare function recordClick(input: {
    ip: string;
    ua: string;
    email?: string;
    ref?: string;
}): Promise<{
    ok: boolean;
    deduped?: boolean;
    rateLimited?: boolean;
}>;
export declare function getStats(opts?: {
    includeAdmin?: boolean;
}): Promise<Stats>;
export declare function listEmails(opts: {
    limit: number;
    offset: number;
}): Promise<InterestRow[]>;
export declare function exportCsv(): Promise<string>;
export declare function recordBurstCheck(): Promise<{
    thisHour: number;
    threshold: number;
}>;
export {};
//# sourceMappingURL=interest-store.d.ts.map