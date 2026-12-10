// Preserve explicit legacy background when moving an existing batch to one brief.
export function handoffBrief(instruction: string, purpose: string, zh: boolean): string {
  const background = purpose.trim();
  if (!background || instruction.includes(background)) return instruction;
  return `${zh ? "补充背景：" : "Background:"}\n${background}${instruction ? `\n\n${instruction}` : ""}`;
}
