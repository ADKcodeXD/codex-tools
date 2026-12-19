import { invoke } from "@tauri-apps/api/core";
import { useState } from "react";
import { useI18n } from "../../i18n/I18nProvider";
import type { AccountEnvironment } from "../../types/app";
import type { CodexController } from "../../types/workspace";
import { assignEnvironment, editEnvironment, indexEnvironments } from "../../utils/accountEnvironments";
import { PageFrame, SectionGroup } from "../ui/PageFrame";
import "../../styles/environments.css";

export function EnvironmentsView({ c }: { c: CodexController }) {
  const { copy: { environments: text } } = useI18n();
  const [draft, setDraft] = useState<AccountEnvironment[] | null>(null);
  const [checking, setChecking] = useState("");
  const [error, setError] = useState("");
  const [confirmRestart, setConfirmRestart] = useState(false);
  const [launched, setLaunched] = useState(false);
  const groups = draft ?? c.settings.accountEnvironments ?? [];
  const byKey = indexEnvironments(groups);
  const current = c.accounts.find((account) => account.isCurrent);
  const accounts = new Map(c.accounts.map((account) => [account.accountKey, account]));
  if (current) accounts.set(current.accountKey, current);
  const busy = c.loading || !!checking || c.savingSettings || c.authBusy || !!c.switchingId;
  const duplicate = [groups.map((g) => g.name.trim()), groups.map((g) => g.port),
    groups.flatMap((g) => g.exitIp ? [g.exitIp] : [])].some((list) => new Set<string | number>(list).size !== list.length);
  const invalid = groups.some((g) => !g.name.trim() || !validPort(g.port));

  function change(next: AccountEnvironment[]) {
    setDraft(next);
    setError("");
    setLaunched(false);
    setConfirmRestart(false);
  }

  function edit(id: string, patch: Partial<AccountEnvironment>) {
    change(groups.map((group) => group.id === id ? editEnvironment(group, patch) : group));
  }

  async function run(id: string, task: () => Promise<void>) {
    setChecking(id);
    setError("");
    setLaunched(false);
    try {
      await task();
    } catch (reason) {
      setError(String(reason));
    } finally {
      setChecking("");
    }
  }

  function save() {
    void run("save", async () => {
      const accountEnvironments = groups.map((group) => ({
        ...group, name: group.name.trim(), remark: group.remark.trim(),
      }));
      await c.updateSettings({ accountEnvironments }, { throwOnError: true });
      setDraft(null);
    });
  }

  function restart() {
    if (!current) return;
    void run("restart", async () => {
      setConfirmRestart(false);
      await invoke("restart_account_environment", { id: current.id });
      setLaunched(true);
    });
  }

  return (
    <PageFrame kind="settings" className="environmentPage">
      <div className="environmentToolbar">
        <button className="ghost" disabled={busy} onClick={() => change([...groups, {
          id: crypto.randomUUID(), name: "", remark: "", port: 0, exitIp: null, accountKeys: [],
        }])}>＋ {text.add}</button>
        <div className="uiPageActions">
          {draft && <button className="ghost" disabled={busy} onClick={() => { setDraft(null); setError(""); }}>{text.discard}</button>}
          <button className="primary" disabled={busy || !draft || invalid || duplicate} onClick={save}>{text.save}</button>
        </div>
        {(error || duplicate) && <div role="alert" className="uiFieldError">{error || text.duplicate}</div>}
      </div>
      <SectionGroup title={text.exits}>
        <p>{text.hint}</p>
        <div className="environmentPanel">
          {!groups.length && <p className="environmentEmpty">{text.empty}</p>}
          {groups.map((group, index) => {
            const assigned = group.accountKeys.filter((key) => accounts.has(key)).length;
            const number = String(index + 1).padStart(2, "0");
            return (
              <fieldset key={group.id} className="environmentEntry" disabled={busy}>
                <div className="environmentFields">
                  <label>{text.name}
                    <input value={group.name} placeholder={"# " + number}
                      onChange={(e) => edit(group.id, { name: e.target.value })} />
                  </label>
                  <label>{text.port}
                    <input type="number" min={1} max={65535} value={group.port || ""}
                      onChange={(e) => edit(group.id, { port: Number(e.target.value) })} />
                  </label>
                  <label>{text.remark}
                    <input value={group.remark} onChange={(e) => edit(group.id, { remark: e.target.value })} />
                  </label>
                </div>
                <div className="environmentActions">
                  <span className="environmentIp">{group.exitIp || text.unpinned}</span>
                  <button className="ghost" disabled={!validPort(group.port)} onClick={() => void run(group.id, async () => {
                    const exitIp = await invoke<string>("check_environment_exit", { port: group.port });
                    edit(group.id, { exitIp });
                  })}>{checking === group.id ? "…" : group.exitIp ? text.recheck : text.check}</button>
                  {group.exitIp && <button className="ghost" onClick={() => edit(group.id, { exitIp: null })}>{text.unpin}</button>}
                  <span className="environmentDelete" title={assigned ? text.move : undefined}>
                    <button className="ghost" disabled={assigned > 0}
                      onClick={() => change(groups.filter((item) => item.id !== group.id))}>{text.remove}</button>
                  </span>
                </div>
              </fieldset>
            );
          })}
        </div>
        <p>{text.privacy}</p>
      </SectionGroup>
      <SectionGroup title={text.accounts + " · " + accounts.size}>
        <div className="environmentPanel">
          {!accounts.size && <p className="environmentEmpty">{text.noAccounts}</p>}
          {[...accounts].map(([key, account]) => {
            const group = byKey.get(key);
            return (
              <label className="environmentAssignment" key={key}>
                <span>
                  <strong>{account.label || account.email || account.accountId}</strong>
                  {account.isCurrent && <small>{text.current}</small>}
                  {group && <span className="environmentRoute">
                    {[group.remark, group.exitIp, "127.0.0.1:" + group.port].filter(Boolean).join(" · ")}
                  </span>}
                </span>
                <select disabled={busy} value={group?.id ?? ""}
                  onChange={(e) => change(assignEnvironment(groups, key, e.target.value))}>
                  <option value="">{text.none}</option>
                  {groups.map((item, index) => <option key={item.id} value={item.id}>{item.name || "# " + (index + 1)}</option>)}
                </select>
              </label>
            );
          })}
        </div>
        <p>{text.scope}</p>
        {current && <div className="environmentActions">
          {confirmRestart ? <>
            <span>{text.warning}</span>
            <button className="ghost" disabled={busy} onClick={() => setConfirmRestart(false)}>{text.discard}</button>
            <button className="primary" disabled={busy} onClick={restart}>{text.confirm}</button>
          </> : <button className="ghost" disabled={busy || !!draft} onClick={() => setConfirmRestart(true)}>{text.restart}</button>}
          {launched && <span role="status">{text.launched}</span>}
        </div>}
      </SectionGroup>
    </PageFrame>
  );
}

function validPort(port: number) {
  return Number.isInteger(port) && port > 0 && port <= 65535;
}
