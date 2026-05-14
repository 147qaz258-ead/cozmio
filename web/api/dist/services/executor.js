import { db } from "../db/index.js";
import { tasks, taskEvents } from "../db/schema.js";
import { eq } from "drizzle-orm";
export async function runCloudTask(taskId) {
    console.log(`Starting Cloud Executor for task: ${taskId}`);
    const updateStatus = async (status) => {
        await db.update(tasks).set({ status, updatedAt: new Date() }).where(eq(tasks.id, taskId));
    };
    const addEvent = async (type, message) => {
        await db.insert(taskEvents).values({
            taskId,
            eventType: type,
            message,
        });
    };
    try {
        await updateStatus("processing");
        await addEvent("note_added", "Cloud Executor 已拉起，正在连接核心 Agent...");
        // Simulate Agent Thinking
        await new Promise(r => setTimeout(r, 2000));
        await addEvent("note_added", "Architect Agent 正在分析指令上下文...");
        // Simulate Action
        await new Promise(r => setTimeout(r, 3000));
        await addEvent("note_added", "正在检索云端知识库，提取相关参考资料...");
        // Simulate Completion
        await new Promise(r => setTimeout(r, 2000));
        await updateStatus("done");
        await db.update(tasks).set({
            resultSummary: "任务执行完成。已成功分析并提取核心逻辑点。",
            updatedAt: new Date()
        }).where(eq(tasks.id, taskId));
        await addEvent("result_added", "执行完毕，结果已就绪。");
        console.log(`Task ${taskId} completed successfully.`);
    }
    catch (err) {
        console.error(`Task ${taskId} failed:`, err);
        await updateStatus("failed");
        await db.update(tasks).set({ errorMessage: err.message }).where(eq(tasks.id, taskId));
        await addEvent("status_change", `执行失败: ${err.message}`);
    }
}
//# sourceMappingURL=executor.js.map