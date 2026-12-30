import { getVersion } from "@tauri-apps/api/app";
import { relaunch } from "@tauri-apps/plugin-process";
import type { AppUpdateInfo, AppUpdateProgress } from "../types";
import { requireTauriRuntime } from "./tauriRuntime";

export interface AppUpdateApi {
  getCurrentAppVersion(): Promise<string>;
  checkForAppUpdate(proxy?: string): Promise<AppUpdateInfo | null>;
  downloadAndInstallAppUpdate(
    onProgress: (progress: AppUpdateProgress) => void,
    proxy?: string,
  ): Promise<void>;
  relaunchApp(): Promise<void>;
}

const DISABLED_UPDATE_MESSAGE =
  "In-app updates are disabled in this SkillScout fork so an upstream release cannot overwrite the skill-guard changes.";

export function createAppUpdateApi(): AppUpdateApi {
  return {
    async getCurrentAppVersion() {
      requireTauriRuntime("App version lookup");
      return getVersion();
    },
    async checkForAppUpdate(_proxy) {
      requireTauriRuntime("App update checks");
      throw new Error(DISABLED_UPDATE_MESSAGE);
    },
    async downloadAndInstallAppUpdate(_onProgress, _proxy) {
      requireTauriRuntime("App updates");
      throw new Error(DISABLED_UPDATE_MESSAGE);
    },
    async relaunchApp() {
      requireTauriRuntime("App relaunch");
      await relaunch();
    },
  };
}
