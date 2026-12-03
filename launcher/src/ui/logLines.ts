/** The last critical log line and the one after it (shadPS4 puts assertion details there). */
export function criticalLines(tail: string[]): string[] {
  for (let i = tail.length - 1; i >= 0; i--) {
    if (tail[i].includes("<Critical>")) return tail.slice(i, i + 2);
  }
  return [];
}
