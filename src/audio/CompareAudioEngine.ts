import type { CandidateSlot } from "../api/types";

export interface DeckState {
  buffer: AudioBuffer | null;
  gainDb: number;
  durationSec: number;
}

export class CompareAudioEngine {
  private ctx: AudioContext | null = null;
  private decks: Record<CandidateSlot, DeckState> = {
    a: { buffer: null, gainDb: 0, durationSec: 0 },
    b: { buffer: null, gainDb: 0, durationSec: 0 },
  };
  private activeSlot: CandidateSlot = "a";
  private isPlaying = false;
  private levelMatchEnabled = true;
  private currentSource: AudioBufferSourceNode | null = null;
  private currentGain: GainNode | null = null;
  private startedAtCtxTime = 0;
  private offsetSec = 0;
  private rafId: number | null = null;
  private onProgress: (slot: CandidateSlot, progress: number, playing: boolean) => void;

  constructor(onProgress: (slot: CandidateSlot, progress: number, playing: boolean) => void) {
    this.onProgress = onProgress;
  }

  private ensureContext(): AudioContext {
    if (!this.ctx) {
      const Ctx = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
      this.ctx = new Ctx();
    }
    if (this.ctx.state === "suspended") {
      void this.ctx.resume();
    }
    return this.ctx;
  }

  async loadBase64(slot: CandidateSlot, base64Data: string, gainDb: number): Promise<void> {
    const ctx = this.ensureContext();
    const bin = atob(base64Data);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) {
      bytes[i] = bin.charCodeAt(i);
    }
    const decoded = await ctx.decodeAudioData(bytes.buffer.slice(0));
    this.decks[slot] = {
      buffer: decoded,
      gainDb,
      durationSec: decoded.duration || 0.001,
    };
  }

  clear() {
    this.stopSource();
    this.isPlaying = false;
    this.offsetSec = 0;
    this.decks = {
      a: { buffer: null, gainDb: 0, durationSec: 0 },
      b: { buffer: null, gainDb: 0, durationSec: 0 },
    };
    this.onProgress(this.activeSlot, 0, false);
  }

  setLevelMatchEnabled(enabled: boolean) {
    this.levelMatchEnabled = enabled;
    if (this.currentGain && this.ctx) {
      const db = enabled ? this.decks[this.activeSlot].gainDb : 0;
      this.currentGain.gain.setValueAtTime(Math.pow(10, db / 20), this.ctx.currentTime);
    }
  }

  getCurrentPositionSec(): number {
    if (!this.isPlaying || !this.ctx) {
      return this.offsetSec;
    }
    return this.offsetSec + (this.ctx.currentTime - this.startedAtCtxTime);
  }

  getRelativeProgress(): number {
    const dur = this.decks[this.activeSlot].durationSec;
    if (!dur) return 0;
    return Math.max(0, Math.min(1, this.getCurrentPositionSec() / dur));
  }

  play(slot?: CandidateSlot) {
    const target = slot ?? this.activeSlot;
    const deck = this.decks[target];
    if (!deck.buffer) return;
    if (target !== this.activeSlot) {
      this.switchSlot(target, true);
      return;
    }
    this.startPlayback(target, this.offsetSec);
  }

  pause() {
    if (!this.isPlaying) return;
    this.offsetSec = this.getCurrentPositionSec();
    this.stopSource();
    this.isPlaying = false;
    this.stopRaf();
    this.onProgress(this.activeSlot, this.getRelativeProgress(), false);
  }

  togglePlayPause(slot?: CandidateSlot) {
    const target = slot ?? this.activeSlot;
    if (target !== this.activeSlot) {
      this.switchSlot(target, true);
      return;
    }
    if (this.isPlaying) {
      this.pause();
    } else {
      this.play(target);
    }
  }

  /** Switch between A and B while keeping the exact same relative position. */
  switchSlot(newSlot: CandidateSlot, autoPlayIfReady = this.isPlaying) {
    const rel = this.getRelativeProgress();
    const wasPlaying = this.isPlaying || autoPlayIfReady;
    this.stopSource();
    this.isPlaying = false;
    this.activeSlot = newSlot;
    const targetDeck = this.decks[newSlot];
    this.offsetSec = targetDeck.buffer ? rel * targetDeck.durationSec : 0;

    if (wasPlaying && targetDeck.buffer) {
      this.startPlayback(newSlot, this.offsetSec);
    } else {
      this.onProgress(newSlot, rel, false);
    }
  }

  seekRelative(slot: CandidateSlot, fraction: number) {
    const clamped = Math.max(0, Math.min(1, fraction));
    const deck = this.decks[slot];
    if (!deck.buffer) return;
    this.activeSlot = slot;
    this.offsetSec = clamped * deck.durationSec;
    if (this.isPlaying) {
      this.startPlayback(slot, this.offsetSec);
    } else {
      this.onProgress(slot, clamped, false);
    }
  }

  private startPlayback(slot: CandidateSlot, fromSec: number) {
    const deck = this.decks[slot];
    if (!deck.buffer) return;
    const ctx = this.ensureContext();
    this.stopSource();

    const startOffset = fromSec >= deck.durationSec - 0.05 ? 0 : fromSec;
    const source = ctx.createBufferSource();
    source.buffer = deck.buffer;

    const gainNode = ctx.createGain();
    const db = this.levelMatchEnabled ? deck.gainDb : 0;
    gainNode.gain.setValueAtTime(Math.pow(10, db / 20), ctx.currentTime);

    source.connect(gainNode);
    gainNode.connect(ctx.destination);

    this.startedAtCtxTime = ctx.currentTime;
    this.offsetSec = startOffset;
    this.isPlaying = true;
    this.currentSource = source;
    this.currentGain = gainNode;

    source.onended = () => {
      if (this.currentSource === source) {
        this.isPlaying = false;
        this.offsetSec = 0;
        this.stopRaf();
        this.onProgress(this.activeSlot, 0, false);
      }
    };

    source.start(0, startOffset);
    this.startRaf();
  }

  private stopSource() {
    if (this.currentSource) {
      this.currentSource.onended = null;
      try {
        this.currentSource.stop();
      } catch {
        // ignore already stopped
      }
      this.currentSource.disconnect();
      this.currentSource = null;
    }
    if (this.currentGain) {
      this.currentGain.disconnect();
      this.currentGain = null;
    }
  }

  private startRaf() {
    this.stopRaf();
    const tick = () => {
      if (!this.isPlaying) return;
      this.onProgress(this.activeSlot, this.getRelativeProgress(), true);
      this.rafId = requestAnimationFrame(tick);
    };
    this.rafId = requestAnimationFrame(tick);
  }

  private stopRaf() {
    if (this.rafId !== null) {
      cancelAnimationFrame(this.rafId);
      this.rafId = null;
    }
  }
}
