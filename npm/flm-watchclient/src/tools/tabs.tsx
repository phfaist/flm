// The tabs of the panel, in their order, and those that the tools page offers: the Help tab
// when the program that runs the preview gives the help pages, and the Viewer tab outside
// the window of a program (`IN_APP`), which has a Preferences window for the viewer
// settings. Nothing here reads the page's address or its state (`offeredTabs` in
// `panel.tsx`), so that the tests can run each case.

import type { ComponentChildren } from 'preact';
import type { IconName } from './controls/icon';
import { ExportTab } from './panels/export';
import { HelpTab } from './panels/help';
import { MetadataTab } from './panels/metadata';
import { OutlineTab } from './panels/outline';
import { ProblemsTab, problemCount } from './panels/problems';
import { SettingsTab } from './panels/settings';
import { ViewerTab } from './panels/viewer';

/** What decides which tabs the tools page offers. */
export interface TabHost {
  /** Whether the program that runs the preview gives the help pages (`help` of `hello`). */
  help: boolean;
  /** Whether the tools page is shown in the window of a program (`IN_APP`). */
  inApp: boolean;
}

/**
 * A tab of the panel: its icon, its name, its tooltip (the name, when not said), a count
 * beside the name, its content, whether it is offered (always, when not said), and whether
 * it stands at the right end of the tab row.
 */
export interface Tab {
  id: string;
  name: string;
  title?: string;
  icon: IconName;
  count?: () => string | null;
  content: () => ComponentChildren;
  offered?: (host: TabHost) => boolean;
  end?: boolean;
}

/** The tabs, in their order. */
export const TABS: Tab[] = [
  { id: 'problems', name: 'Problems', icon: 'circle-alert', count: problemCount, content: () => <ProblemsTab /> },
  { id: 'outline', name: 'Outline', icon: 'list', content: () => <OutlineTab /> },
  { id: 'help', name: 'Help', icon: 'circle-help', content: () => <HelpTab />, offered: (host) => host.help },
  { id: 'metadata', name: 'Metadata', icon: 'tag', content: () => <MetadataTab /> },
  { id: 'settings', name: 'Settings', icon: 'sliders-horizontal', content: () => <SettingsTab /> },
  { id: 'export', name: 'Export', icon: 'download', content: () => <ExportTab /> },
  // In a program's window, the viewer settings are in its Preferences window.
  {
    id: 'viewer',
    name: 'Viewer',
    title: 'Viewer settings',
    icon: 'settings',
    content: () => <ViewerTab />,
    offered: (host) => !host.inApp,
    end: true,
  },
];

/** The tabs that the tools page offers to `host`, in their order. */
export function tabsOffered(host: TabHost): Tab[] {
  return TABS.filter((each) => each.offered?.(host) ?? true);
}
