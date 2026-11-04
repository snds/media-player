// Hand-written for this spike. In the real thing these are generated from one crate (CORE-096).
export type Action =
  | 'Start' | 'Refresh'
  | { OpenDetails: { item_id: string } }
  | { RemoveFromContinueWatching: { item_id: string } };
export type LoadStatus = 'Idle' | 'Loading' | 'Fresh' | { Failed: { text: string; retryable: boolean } };
export interface Progress { percent: number; label: string }
export interface CardModel {
  item_id: string; title: string; subtitle: string | null; art_color: string;
  progress: Progress | null; badges: string[]; primary: Action; primary_label: string;
  context: Action[]; a11y: string;
}
export interface Rail { id: string; title: string; kind: string; items: CardModel[] }
export interface HomeState { status: LoadStatus; profile: { name: string; is_child: boolean } | null; rails: Rail[]; banner: string | null }
export interface Snapshot { version: number; state: HomeState; digest: string; json: string }
