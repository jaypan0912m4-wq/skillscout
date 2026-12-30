import { ShieldAlert } from "lucide-react";
import { useState } from "react";
import type { TFunction } from "../i18n";
import type { ConflictReport } from "../types";
import { IconTile } from "./IconTile";
import { Sheet } from "./Sheet";

export interface ConflictDialogState {
  report: ConflictReport;
  operationLabel: string;
  onProceed: (overrideProtected: boolean) => Promise<void>;
}

interface ConflictDialogProps {
  state: ConflictDialogState | null;
  t: TFunction;
  onClose: () => void;
}

function reasonLabel(reason: string, t: TFunction) {
  switch (reason) {
    case "already-exists":
      return t("conflict.reason.exists");
    case "managed-by-skillshare":
      return t("conflict.reason.skillshare");
    case "managed-by-orca":
      return t("conflict.reason.orca");
    case "protected-list":
      return t("conflict.reason.protected");
    case "foreign-link":
      return t("conflict.reason.foreignLink");
    default:
      return reason;
  }
}

export function ConflictDialog({ state, t, onClose }: ConflictDialogProps) {
  const [overrideProtected, setOverrideProtected] = useState(false);
  const needsProtected = Boolean(state?.report.requiresProtectedOverride);
  const canProceed = !needsProtected || overrideProtected;

  return (
    <Sheet
      open={Boolean(state)}
      title={t("conflict.title")}
      size="md"
      closeLabel={t("common.close")}
      onClose={() => {
        setOverrideProtected(false);
        onClose();
      }}
    >
      {state ? (
        <>
          <div className="sheet__body">
            <div className="alert">
              <IconTile large tone="danger" icon={ShieldAlert} size={17} />
              <p className="conflict-copy">{t("conflict.body", { operation: state.operationLabel })}</p>
              <div className="conflict-list">
                {state.report.conflicts.map((item) => (
                  <div className="conflict-item" key={`${item.path}:${item.skillName}`}>
                    <strong className="mono">{item.path}</strong>
                    <span>{t("conflict.owner", { owner: item.owner })}</span>
                    <span>{item.reasons.map((reason) => reasonLabel(reason, t)).join(" · ")}</span>
                  </div>
                ))}
              </div>
              {needsProtected ? (
                <label className="conflict-override">
                  <input
                    type="checkbox"
                    checked={overrideProtected}
                    onChange={(event) => setOverrideProtected(event.target.checked)}
                  />
                  {t("conflict.overrideProtected")}
                </label>
              ) : null}
            </div>
          </div>
          <div className="sheet__footer">
            <button
              className="btn btn--secondary"
              type="button"
              onClick={() => {
                setOverrideProtected(false);
                onClose();
              }}
            >
              {t("common.cancel")}
            </button>
            <button
              className="btn btn--danger"
              type="button"
              disabled={!canProceed}
              onClick={() => {
                const allowed = overrideProtected;
                setOverrideProtected(false);
                void state.onProceed(allowed);
              }}
            >
              {t("conflict.proceed")}
            </button>
          </div>
        </>
      ) : null}
    </Sheet>
  );
}
