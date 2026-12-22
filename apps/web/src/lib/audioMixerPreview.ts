import type { AudioMixConfig } from '../types/api';

interface TrackChannel {
  audio: HTMLAudioElement;
  gain: GainNode;
}

type PitchMediaElement = HTMLAudioElement & {
  preservesPitch?: boolean;
  webkitPreservesPitch?: boolean;
};

/**
 * Synchronized 3-track Web Audio API mixer for live preview of isolated Game / Mic / Discord tracks
 * demuxed via FFmpeg `-c copy` while the central `<video>` element stays muted.
 */
export class AudioMixerPreview {
  private ctx: AudioContext | null = null;
  private game: TrackChannel | null = null;
  private mic: TrackChannel | null = null;
  private discord: TrackChannel | null = null;
  private playbackRate = 1;
  private preservesPitch = true;

  load(urls: {
    game: string | null;
    mic: string | null;
    discord: string | null;
  }) {
    this.dispose();
    if (!urls.game && !urls.mic && !urls.discord) return;

    const ctx = new AudioContext();
    this.ctx = ctx;

    const createTrack = (url: string | null): TrackChannel | null => {
      if (!url) return null;
      const audio = new Audio(url) as PitchMediaElement;
      audio.crossOrigin = 'anonymous';
      audio.preload = 'auto';
      audio.playbackRate = this.playbackRate;
      if ('preservesPitch' in audio) audio.preservesPitch = this.preservesPitch;
      if ('webkitPreservesPitch' in audio) audio.webkitPreservesPitch = this.preservesPitch;
      const source = ctx.createMediaElementSource(audio);
      const gain = ctx.createGain();
      source.connect(gain).connect(ctx.destination);
      return { audio, gain };
    };

    this.game = createTrack(urls.game);
    this.mic = createTrack(urls.mic);
    this.discord = createTrack(urls.discord);
  }

  hasTracks(): boolean {
    return Boolean(this.game || this.mic || this.discord);
  }

  applyMix(mix: AudioMixConfig, globalMute: boolean) {
    const setGain = (ch: TrackChannel | null, vol: number, muted: boolean) => {
      if (!ch) return;
      ch.gain.gain.value = globalMute || muted ? 0 : Math.max(0, Math.min(2, vol));
    };
    setGain(this.game, mix.game_volume, mix.game_muted);
    setGain(this.mic, mix.mic_volume, mix.mic_muted);
    setGain(this.discord, mix.discord_volume, mix.discord_muted);
  }

  setPlaybackRate(rate: number) {
    this.playbackRate = Math.max(0.25, Math.min(4, rate));
    for (const ch of [this.game, this.mic, this.discord]) {
      if (ch) ch.audio.playbackRate = this.playbackRate;
    }
  }

  setPreservesPitch(preserve: boolean) {
    this.preservesPitch = preserve;
    for (const ch of [this.game, this.mic, this.discord]) {
      if (!ch) continue;
      const el = ch.audio as PitchMediaElement;
      if ('preservesPitch' in el) el.preservesPitch = preserve;
      if ('webkitPreservesPitch' in el) el.webkitPreservesPitch = preserve;
    }
  }

  seek(timeSec: number) {
    const target = Math.max(0, timeSec);
    for (const ch of [this.game, this.mic, this.discord]) {
      if (ch && Math.abs(ch.audio.currentTime - target) > 0.04) {
        ch.audio.currentTime = target;
      }
    }
  }

  syncIfDrifted(timeSec: number, maxDriftSec = 0.12) {
    const target = Math.max(0, timeSec);
    for (const ch of [this.game, this.mic, this.discord]) {
      if (ch && !ch.audio.paused && Math.abs(ch.audio.currentTime - target) > maxDriftSec) {
        ch.audio.currentTime = target;
      }
    }
  }

  async play(timeSec: number) {
    if (this.ctx && this.ctx.state === 'suspended') {
      await this.ctx.resume().catch(() => {});
    }
    this.seek(timeSec);
    for (const ch of [this.game, this.mic, this.discord]) {
      if (ch) {
        ch.audio.playbackRate = this.playbackRate;
        ch.audio.play().catch(() => {});
      }
    }
  }

  pause() {
    for (const ch of [this.game, this.mic, this.discord]) {
      if (ch) ch.audio.pause();
    }
  }

  dispose() {
    this.pause();
    for (const ch of [this.game, this.mic, this.discord]) {
      if (ch) {
        ch.audio.src = '';
        ch.audio.load();
      }
    }
    this.game = null;
    this.mic = null;
    this.discord = null;
    if (this.ctx) {
      this.ctx.close().catch(() => {});
      this.ctx = null;
    }
  }
}
