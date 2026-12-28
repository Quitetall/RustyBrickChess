export declare const API_VERSION: 1;
export type Orientation = "white" | "black";
export type Theme = "blue" | "green" | "brown" | "look" | "custom";
export type Variant = "standard" | "chess960";
export type Format =
  | "fen"
  | "pgn"
  | "san"
  | "uci"
  | "uci960"
  | "position"
  | "epd"
  | "shredder"
  | "ascii"
  | "svg";
export interface BoardOptions {
  fen?: string;
  pgn?: string;
  orientation?: Orientation;
  variant?: Variant;
  theme?: Theme;
  pieces?: string;
  readOnly?: boolean;
  coordinates?: boolean;
  controls?: boolean;
  moves?: boolean;
  evaluation?: boolean;
  language?: string;
}
export interface Position {
  fen: string;
  start: string;
  ply: number;
  length: number;
  moves: string[];
  legal: string[];
  orientation: Orientation;
  variant: string;
  theme: Theme;
  pieces: string;
  readOnly: boolean;
  shapes: Record<string, unknown>[];
  material: number;
}
export type BoardEvent = { event: string; [key: string]: unknown };
export type BoardChange = CustomEvent<{ state: Position; events: BoardEvent[] }>;
export interface Board {
  state(): Position;
  play(move: string): BoardEvent[];
  go(index: number): BoardEvent[];
  flip(): BoardEvent[];
  loadFen(fen: string): BoardEvent[];
  loadPgn(pgn: string): BoardEvent[];
  command(cmd: { cmd: "export"; format: Format }): string;
  command(cmd: { cmd: string; [key: string]: unknown }): BoardEvent[];
  export(format: Format): string;
  setReadOnly(locked: boolean): void;
  setEvaluation(cp?: number | null, mate?: number | null): void;
  clearShapes(): void;
  destroy(): void;
}
export function mountBoard(container: HTMLElement, options?: BoardOptions): Promise<Board>;
