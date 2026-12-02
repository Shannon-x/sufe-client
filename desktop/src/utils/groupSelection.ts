import type { ProxyGroup } from "../types";

export function automaticGroup(group: ProxyGroup): boolean {
  return group.type === "URLTest" || group.type === "Fallback";
}

export function selectableGroup(group: ProxyGroup): boolean {
  return group.type === "Selector" || automaticGroup(group);
}

// Find a route through the primary group. Do not switch unrelated policy
// groups just because they also contain the requested node.
export function nodeRoute(
  root: ProxyGroup | null,
  groups: ProxyGroup[],
  node: string,
) {
  const byName = new Map(groups.map((group) => [group.name, group]));
  if (!root || !selectableGroup(root)) return null;
  const queue = [root];
  const parent = new Map<string, ProxyGroup | null>([[root.name, null]]);
  for (let index = 0; index < queue.length; index++) {
    const group = queue[index];
    if (group.all.includes(node)) {
      const path: Array<{ group: ProxyGroup; member: string }> = [];
      let member = node;
      let step: ProxyGroup | null = group;
      while (step) {
        path.push({ group: step, member });
        member = step.name;
        step = parent.get(step.name) ?? null;
      }
      return path;
    }
    for (const member of group.all) {
      const child = byName.get(member);
      if (!child || parent.has(member) || !selectableGroup(child)) continue;
      parent.set(member, group);
      queue.push(child);
    }
  }
  return null;
}
