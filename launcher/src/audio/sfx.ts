/** Short UI blips, synthesised at runtime so that no sound files are needed. */
type Sound = "move" | "confirm" | "back";

interface Tone {
  type: OscillatorType;
  from: number;
  to: number;
  length: number;
  gain: number;
}

const tones: Record<Sound, Tone> = {
  move: { type: "sine", from: 520, to: 600, length: 0.035, gain: 0.05 },
  confirm: { type: "triangle", from: 520, to: 880, length: 0.06, gain: 0.08 },
  back: { type: "triangle", from: 520, to: 340, length: 0.055, gain: 0.06 },
};

let context: AudioContext | null = null;

export function playSound(sound: Sound): void {
  // Sound is decoration: it must never break navigation.
  try {
    context ??= new AudioContext();
    if (context.state === "suspended") void context.resume();
    const { type, from, to, length, gain } = tones[sound];
    const start = context.currentTime;
    const oscillator = context.createOscillator();
    const volume = context.createGain();
    oscillator.type = type;
    oscillator.frequency.setValueAtTime(from, start);
    oscillator.frequency.exponentialRampToValueAtTime(to, start + length);
    volume.gain.setValueAtTime(0, start);
    volume.gain.linearRampToValueAtTime(gain, start + 0.005);
    volume.gain.exponentialRampToValueAtTime(0.001, start + length);
    oscillator.connect(volume).connect(context.destination);
    oscillator.start(start);
    oscillator.stop(start + length);
  } catch (error) {
    console.warn("sound unavailable", error);
  }
}
