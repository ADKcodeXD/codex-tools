import type { AccountEnvironment } from "../types/app";

export function indexEnvironments(groups: AccountEnvironment[]) {
  const index = new Map<string, AccountEnvironment>();
  for (const group of groups) {
    for (const key of group.accountKeys) index.set(key, group);
  }
  return index;
}

export function assignEnvironment(groups: AccountEnvironment[], key: string, id: string) {
  return groups.map((group) => {
    const keys = group.accountKeys.filter((item) => item !== key);
    if (group.id === id) keys.push(key);
    return { ...group, accountKeys: keys };
  });
}

export function editEnvironment(group: AccountEnvironment, patch: Partial<AccountEnvironment>) {
  const next = { ...group, ...patch };
  if (next.port !== group.port) next.exitIp = null;
  return next;
}
