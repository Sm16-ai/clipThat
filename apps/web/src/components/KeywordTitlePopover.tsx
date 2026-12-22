import React, { useState } from 'react';
import { Check, Hash, X } from 'lucide-react';
import type { KeywordTag } from '../types/api';

interface KeywordTitlePopoverProps {
  initialTitle: string;
  keywords: KeywordTag[];
  onSave: (newTitle: string) => Promise<void>;
  onClose: () => void;
}

export function KeywordTitlePopover({
  initialTitle,
  keywords,
  onSave,
  onClose,
}: KeywordTitlePopoverProps) {
  const [title, setTitle] = useState(initialTitle);
  const [saving, setSaving] = useState(false);

  const appendKeyword = (label: string) => {
    setTitle((prev) => {
      const trimmed = prev.trim();
      if (!trimmed) return label;
      const parts = trimmed.split(/\s+/);
      if (parts.some((p) => p.toLowerCase() === label.toLowerCase())) {
        return trimmed;
      }
      return `${trimmed} ${label}`;
    });
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = title.trim();
    if (!trimmed) return;
    setSaving(true);
    try {
      await onSave(trimmed);
      onClose();
    } finally {
      setSaving(false);
    }
  };

  return (
    <div
      onClick={(e) => e.stopPropagation()}
      className="absolute left-0 right-0 top-full mt-1 z-30 bg-chrome border border-border rounded-lg p-3 shadow-lg"
    >
      <div className="flex items-center justify-between mb-2">
        <span className="text-[11px] font-medium text-zinc-400 flex items-center gap-1">
          <Hash className="w-3 h-3" />
          Constructeur de titre rapide
        </span>
        <button
          type="button"
          onClick={onClose}
          className="text-zinc-500 hover:text-zinc-200 p-0.5"
        >
          <X className="w-3.5 h-3.5" />
        </button>
      </div>

      <form onSubmit={handleSubmit} className="space-y-2.5">
        <div className="flex items-center gap-1.5">
          <input
            type="text"
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Escape') onClose();
            }}
            autoFocus
            placeholder="Titre du clip..."
            className="flex-1 min-w-0 bg-canvas border border-border rounded-md px-2.5 py-1.5 text-xs text-zinc-100 focus:outline-none focus:border-zinc-500"
          />
          <button
            type="button"
            onClick={() => setTitle('')}
            className="px-2 py-1.5 rounded-md bg-surface border border-border text-[11px] text-zinc-400 hover:text-zinc-100"
            title="Vider"
          >
            Vider
          </button>
          <button
            type="submit"
            disabled={saving || !title.trim()}
            className="p-1.5 rounded-md bg-accent hover:bg-accent-hover text-white disabled:opacity-50"
            title="Enregistrer (Entrée)"
          >
            <Check className="w-3.5 h-3.5" />
          </button>
        </div>

        {keywords.length > 0 && (
          <div className="flex flex-wrap gap-1">
            {keywords.map((kw) => (
              <button
                key={kw.id}
                type="button"
                onClick={() => appendKeyword(kw.label)}
                className="px-2 py-1 rounded-md bg-surface hover:bg-surface-hover border border-border text-[11px] text-zinc-300 hover:text-zinc-100 transition-colors"
              >
                + {kw.label}
              </button>
            ))}
          </div>
        )}
      </form>
    </div>
  );
}
