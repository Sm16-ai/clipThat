import { FolderKanban, Settings, Users } from 'lucide-react';
import type { UserProfile } from '../types/api';

export type MainSection = 'my-library' | 'other-library' | 'settings';

interface IconRailProps {
  user: UserProfile;
  activeSection: MainSection;
  onSelectSection: (section: MainSection) => void;
}

export function IconRail({ user, activeSection, onSelectSection }: IconRailProps) {
  const navBtn = (section: MainSection, label: string, icon: React.ReactNode) => {
    const active = activeSection === section;
    return (
      <button
        type="button"
        onClick={() => onSelectSection(section)}
        title={label}
        aria-label={label}
        className={`relative w-10 h-10 rounded-md flex items-center justify-center transition-colors ${
          active
            ? 'bg-accent-subtle text-zinc-100'
            : 'text-zinc-500 hover:text-zinc-200 hover:bg-surface-hover'
        }`}
      >
        {active && (
          <span className="absolute -left-2 top-2 bottom-2 w-0.5 rounded-r bg-accent" />
        )}
        {icon}
      </button>
    );
  };

  return (
    <aside className="hidden md:flex w-14 bg-chrome border-r border-border flex-col items-center justify-between py-3 shrink-0">
      <div className="flex flex-col items-center gap-2">
        {navBtn('my-library', 'Ma Bibliothèque', <FolderKanban className="w-4 h-4" />)}
        {navBtn(
          'other-library',
          `Bibliothèque de ${user.other_display_name}`,
          <Users className="w-4 h-4" />,
        )}
      </div>

      <div className="flex flex-col items-center gap-2">
        {navBtn('settings', 'Paramètres', <Settings className="w-4 h-4" />)}
      </div>
    </aside>
  );
}
