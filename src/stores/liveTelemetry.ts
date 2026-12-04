import { useSyncExternalStore } from "react";
import type { SyllableBreakdown } from "../types";

export interface LiveTelemetryState {
  word: string;
  breakdown: SyllableBreakdown | null;
  latencyUs: number;
  revision: number;
}

let state: LiveTelemetryState = {
  word: "",
  breakdown: null,
  latencyUs: 0,
  revision: 0,
};

const listeners = new Set<() => void>();

function notify() {
  for (const listener of listeners) {
    listener();
  }
}

export function setInitialLatencyUs(latencyUs: number) {
  if (latencyUs > 0 && state.latencyUs === 0) {
    state = { ...state, latencyUs };
    notify();
  }
}

export function pushLiveTelemetry(
  word: string,
  breakdown: SyllableBreakdown | null,
  latencyUs: number
) {
  state = {
    word,
    breakdown,
    latencyUs: latencyUs > 0 ? latencyUs : state.latencyUs,
    revision: state.revision + 1,
  };
  notify();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

function getSnapshot(): LiveTelemetryState {
  return state;
}

export function useLiveTelemetry(): LiveTelemetryState {
  return useSyncExternalStore(subscribe, getSnapshot, getSnapshot);
}
