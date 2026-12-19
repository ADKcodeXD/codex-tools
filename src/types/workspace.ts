import type { useCodexController } from "../hooks/useCodexController";

export type AppTab = "accounts" | "environments" | "analytics" | "proxy" | "settings";
export type CodexController = ReturnType<typeof useCodexController>;
