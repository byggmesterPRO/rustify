export function score(value: number, bump?: number): number {
  return value + (bump ?? 2);
}
