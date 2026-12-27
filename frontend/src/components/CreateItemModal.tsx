import { useState, type FormEvent } from 'react';
import { X } from 'lucide-react';
import type { CreateItemPayload, ItemStatus } from '../types/dashboard';

interface CreateItemModalProps {
  open: boolean;
  onClose: () => void;
  onSubmit: (payload: CreateItemPayload) => Promise<void>;
}

const DEFAULT_CATEGORIES = ['Engineering', 'Infrastructure', 'Finance', 'Operations', 'Security'];

export function CreateItemModal({ open, onClose, onSubmit }: CreateItemModalProps) {
  const [title, setTitle] = useState('');
  const [category, setCategory] = useState('Engineering');
  const [status, setStatus] = useState<ItemStatus>('active');
  const [value, setValue] = useState('1000');
  const [notes, setNotes] = useState('');
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  if (!open) return null;

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    setError(null);
    setSubmitting(true);
    try {
      await onSubmit({
        title,
        category,
        status,
        value: Number(value) || 0,
        notes,
      });
      setTitle('');
      setValue('1000');
      setNotes('');
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to create item');
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <h3>Create New Item</h3>
          <button type="button" className="icon-btn" onClick={onClose} aria-label="Close">
            <X size={18} />
          </button>
        </div>

        <form onSubmit={handleSubmit} className="form">
          {error && <div className="alert-error">{error}</div>}

          <label className="field">
            <span>Title *</span>
            <input
              type="text"
              required
              placeholder="e.g. Deploy Redis cache"
              value={title}
              onChange={(e) => setTitle(e.target.value)}
            />
          </label>

          <div className="field-row">
            <label className="field">
              <span>Category *</span>
              <input
                list="category-suggestions"
                required
                value={category}
                onChange={(e) => setCategory(e.target.value)}
              />
              <datalist id="category-suggestions">
                {DEFAULT_CATEGORIES.map((c) => (
                  <option key={c} value={c} />
                ))}
              </datalist>
            </label>

            <label className="field">
              <span>Status</span>
              <select
                value={status}
                onChange={(e) => setStatus(e.target.value as ItemStatus)}
              >
                <option value="active">active</option>
                <option value="pending">pending</option>
                <option value="completed">completed</option>
                <option value="archived">archived</option>
              </select>
            </label>
          </div>

          <label className="field">
            <span>Value (USD)</span>
            <input
              type="number"
              step="any"
              value={value}
              onChange={(e) => setValue(e.target.value)}
            />
          </label>

          <label className="field">
            <span>Notes</span>
            <textarea
              rows={3}
              placeholder="Optional description..."
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
            />
          </label>

          <div className="modal-actions">
            <button type="button" className="btn-secondary" onClick={onClose}>
              Cancel
            </button>
            <button type="submit" className="btn-primary" disabled={submitting}>
              {submitting ? 'Saving...' : 'Create Item'}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
