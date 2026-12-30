import { describe, expect, it } from "vitest";
import { agentSkillDirs } from "./guard";
import type { AgentInfo } from "../types";

const agents: AgentInfo[] = [
  {
    id: "claude-code",
    displayName: "Claude Code",
    projectSkillsDir: ".claude/skills",
    globalSkillsDir: "C:\\Users\\me\\.claude\\skills",
    isUniversal: false,
    hidden: false,
    detectionStatus: "detected",
    detectionPaths: [],
  },
  {
    id: "cursor",
    displayName: "Cursor",
    projectSkillsDir: ".cursor/skills",
    globalSkillsDir: "/home/me/.cursor/skills",
    isUniversal: false,
    hidden: false,
    detectionStatus: "detected",
    detectionPaths: [],
  },
];

describe("agentSkillDirs", () => {
  it("returns global dirs for selected agents", () => {
    expect(agentSkillDirs(agents, ["claude-code"], "global")).toEqual([
      "C:\\Users\\me\\.claude\\skills",
    ]);
  });

  it("joins project dirs with Windows project roots", () => {
    expect(agentSkillDirs(agents, ["cursor"], "project", "D:\\Projects\\demo")).toEqual([
      "D:\\Projects\\demo\\.cursor\\skills",
    ]);
  });
});
