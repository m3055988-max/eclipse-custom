import {
  Heart,
  House,
  Image,
  MessagesSquare,
  PanelBottom,
  AppWindow,
  MousePointer2,
  Music,
  PawPrint,
  Settings,
  Sparkles,
} from '@lucide/svelte';
import type { Component } from 'svelte';

export type PageId =
  | 'home'
  | 'effects'
  | 'pet'
  | 'wallpapers'
  | 'cursors'
  | 'music'
  | 'discord'
  | 'dock'
  | 'glass'
  | 'support'
  | 'settings';

export interface NavItem {
  id: PageId;
  icon: Component;
}

export const MAIN_NAV: NavItem[] = [
  { id: 'home', icon: House },
  { id: 'effects', icon: Sparkles },
  { id: 'pet', icon: PawPrint },
  { id: 'wallpapers', icon: Image },
  { id: 'dock', icon: PanelBottom },
  { id: 'glass', icon: AppWindow },
  { id: 'cursors', icon: MousePointer2 },
  { id: 'music', icon: Music },
  { id: 'discord', icon: MessagesSquare },
];

export const FOOTER_NAV: NavItem[] = [
  { id: 'support', icon: Heart },
  { id: 'settings', icon: Settings },
];

/** Release that ships each module not built yet (see docs/ROADMAP.md). */
export const PLANNED_IN: Partial<Record<PageId, string>> = {
  wallpapers: '1.0',
  pet: '1.x',
  music: '1.x',
};
