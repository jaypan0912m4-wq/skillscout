import type { AgentInfo, Scope } from "../types";

export function agentSkillDirs(
  agents: AgentInfo[],
  selectedAgentIds: string[],
  scope: Scope,
  projectPath?: string,
): string[] {
  const selected = new Set(selectedAgentIds.map((id) => id.trim().toLowerCase()));
  const dirs: string[] = [];

  for (const agent of agents) {
    if (selected.size > 0 && !selected.has(agent.id.toLowerCase())) {
      continue;
    }
    if (scope === "global") {
      if (agent.globalSkillsDir) dirs.push(agent.globalSkillsDir);
    } else if (agent.projectSkillsDir) {
      const root = projectPath?.trim();
      dirs.push(root ? joinPath(root, agent.projectSkillsDir) : agent.projectSkillsDir);
    }
  }

  return [...new Set(dirs.filter(Boolean))];
}

function joinPath(root: string, relative: string) {
  if (/^[A-Za-z]:[\\/]/.test(relative) || relative.startsWith("/") || relative.startsWith("\\\\")) {
    return relative;
  }
  const separator = root.includes("\\") && !root.includes("/") ? "\\" : "/";
  const normalizedRelative = relative.replace(/^[\\/]+/, "").replace(/[\\/]/g, separator);
  return `${root.replace(/[\\/]+$/, "")}${separator}${normalizedRelative}`;
}
