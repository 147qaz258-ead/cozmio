export declare function sendDailyReport(): Promise<{
    ok: boolean;
    error?: string;
}>;
export declare function sendBurstAlert(thisHour: number): Promise<{
    ok: boolean;
    error?: string;
}>;
export declare function sendWeeklyReport(): Promise<{
    ok: boolean;
    error?: string;
}>;
export declare function sendTestMail(): Promise<{
    ok: boolean;
    error?: string;
}>;
//# sourceMappingURL=notify-mail.d.ts.map