import { useEffect, useState } from 'react';
import { Minus, Plus, X } from 'lucide-react';
import type { ModifierGroup, Product } from '../types';
import { formatVnd } from '../utils/format';

export interface ConfiguredCartSelection {
  product: Product;
  variantId: string | null;
  variantName: string;
  modifierOptionIds: string[];
  modifierNames: string[];
  unitPrice: number;
  quantity: number;
  notes: string;
}

interface PosItemModalProps {
  product: Product | null;
  modifierGroups: ModifierGroup[];
  onClose: () => void;
  onConfirm: (selection: ConfiguredCartSelection) => void;
}

export function PosItemModal({
  product,
  modifierGroups,
  onClose,
  onConfirm,
}: PosItemModalProps) {
  const [variantId, setVariantId] = useState<string | null>(null);
  const [selectedByGroup, setSelectedByGroup] = useState<Record<string, string[]>>({});
  const [quantity, setQuantity] = useState(1);
  const [notes, setNotes] = useState('');
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!product) return;
    const defaultVar =
      product.variants.find((v) => v.is_default) ?? product.variants[0] ?? null;
    setVariantId(defaultVar?.id ?? null);

    const initMods: Record<string, string[]> = {};
    const linked = modifierGroups.filter((g) => product.modifier_group_ids.includes(g.id));
    for (const g of linked) {
      if (g.selection_type === 'single' && g.options.length > 0 && g.is_required) {
        const firstAvail = g.options.find((o) => o.is_available);
        if (firstAvail) initMods[g.id] = [firstAvail.id];
      }
    }
    setSelectedByGroup(initMods);
    setQuantity(1);
    setNotes('');
    setError(null);
  }, [product, modifierGroups]);

  if (!product) return null;

  const linkedGroups = modifierGroups.filter((g) =>
    product.modifier_group_ids.includes(g.id),
  );
  const selectedVariant =
    product.variants.find((v) => v.id === variantId) ?? null;

  const selectedModOptions = linkedGroups.flatMap((g) => {
    const ids = selectedByGroup[g.id] ?? [];
    return g.options.filter((o) => ids.includes(o.id));
  });

  const unitPrice =
    product.base_price +
    (selectedVariant?.price_adjustment ?? 0) +
    selectedModOptions.reduce((sum, o) => sum + o.price_adjustment, 0);
  const lineTotal = unitPrice * quantity;

  const toggleOption = (group: ModifierGroup, optId: string) => {
    setSelectedByGroup((prev) => {
      const current = prev[group.id] ?? [];
      if (group.selection_type === 'single') {
        if (current.includes(optId) && !group.is_required) {
          return { ...prev, [group.id]: [] };
        }
        return { ...prev, [group.id]: [optId] };
      }
      if (current.includes(optId)) {
        return { ...prev, [group.id]: current.filter((id) => id !== optId) };
      }
      return { ...prev, [group.id]: [...current, optId] };
    });
    setError(null);
  };

  const handleConfirm = () => {
    for (const g of linkedGroups) {
      if (g.is_required && (selectedByGroup[g.id] ?? []).length === 0) {
        setError(`Vui lòng chọn "${g.name}".`);
        return;
      }
    }
    onConfirm({
      product,
      variantId: selectedVariant?.id ?? null,
      variantName: selectedVariant?.name ?? '',
      modifierOptionIds: selectedModOptions.map((o) => o.id),
      modifierNames: selectedModOptions.map((o) => o.name),
      unitPrice,
      quantity,
      notes: notes.trim(),
    });
    onClose();
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4 backdrop-blur-xs">
      <div className="flex max-h-[90vh] w-full max-w-lg flex-col overflow-hidden rounded-3xl bg-white shadow-2xl">
        {/* Header */}
        <div className="flex items-start justify-between border-b border-cream-200 bg-cream-50 px-6 py-4">
          <div>
            <p className="text-[11px] font-semibold tracking-wider text-roast-700 uppercase">
              {product.category_name} · {product.sku}
            </p>
            <h3 className="mt-0.5 text-xl font-bold text-espresso-950">
              {product.name}
            </h3>
            {product.description && (
              <p className="mt-0.5 text-xs text-espresso-500">{product.description}</p>
            )}
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-xl p-2 text-espresso-500 hover:bg-cream-200 hover:text-espresso-900"
          >
            <X className="h-5 w-5" />
          </button>
        </div>

        {/* Body */}
        <div className="flex-1 space-y-5 overflow-y-auto px-6 py-5">
          {product.variants.length > 0 && (
            <div>
              <p className="mb-2.5 text-xs font-bold tracking-wider text-espresso-700 uppercase">
                Chọn kích cỡ (Size)
              </p>
              <div className="grid grid-cols-3 gap-2.5">
                {product.variants.map((v) => {
                  const active = variantId === v.id;
                  return (
                    <button
                      key={v.id}
                      type="button"
                      onClick={() => setVariantId(v.id)}
                      className={`flex flex-col items-center rounded-2xl border px-3 py-3 text-sm font-semibold transition ${
                        active
                          ? 'border-roast-500 bg-roast-50 text-roast-900 ring-2 ring-roast-500/30'
                          : 'border-cream-200 bg-white text-espresso-800 hover:border-roast-300'
                      }`}
                    >
                      <span>{v.name}</span>
                      <span className="mt-0.5 text-xs font-medium text-espresso-500 tabular-nums">
                        {formatVnd(product.base_price + v.price_adjustment)}
                      </span>
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          {linkedGroups.map((group) => (
            <div key={group.id}>
              <div className="mb-2.5 flex items-center justify-between">
                <p className="text-xs font-bold tracking-wider text-espresso-700 uppercase">
                  {group.name}
                </p>
                <span className="text-[11px] font-medium text-espresso-500">
                  {group.is_required ? 'Bắt buộc · ' : ''}
                  {group.selection_type === 'single' ? 'Chọn 1' : 'Chọn nhiều'}
                </span>
              </div>
              <div className="flex flex-wrap gap-2">
                {group.options.map((opt) => {
                  const selected = (selectedByGroup[group.id] ?? []).includes(opt.id);
                  return (
                    <button
                      key={opt.id}
                      type="button"
                      disabled={!opt.is_available}
                      onClick={() => toggleOption(group, opt.id)}
                      className={`rounded-xl border px-3.5 py-2 text-xs font-semibold transition ${
                        !opt.is_available
                          ? 'border-cream-200 bg-cream-100 text-espresso-400 line-through'
                          : selected
                            ? 'border-espresso-900 bg-espresso-900 text-cream-50'
                            : 'border-cream-200 bg-cream-50/50 text-espresso-800 hover:border-roast-400'
                      }`}
                    >
                      {opt.name}
                      {opt.price_adjustment > 0 && (
                        <span className="ml-1.5 opacity-80 tabular-nums">
                          +{formatVnd(opt.price_adjustment)}
                        </span>
                      )}
                    </button>
                  );
                })}
              </div>
            </div>
          ))}

          <div>
            <label className="mb-1.5 block text-xs font-bold tracking-wider text-espresso-700 uppercase">
              Ghi chú cho pha chế
            </label>
            <input
              type="text"
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
              placeholder="VD: Ít ngọt hơn chút, pha nóng mang về…"
              className="w-full rounded-xl border border-cream-300 bg-cream-50/50 px-3.5 py-2.5 text-sm text-espresso-900 outline-none transition focus:border-roast-500 focus:bg-white"
            />
          </div>

          {error && (
            <p className="rounded-xl bg-rose-50 px-3.5 py-2 text-xs font-semibold text-rose-700">
              {error}
            </p>
          )}
        </div>

        {/* Footer */}
        <div className="flex items-center justify-between gap-4 border-t border-cream-200 bg-cream-50 px-6 py-4">
          <div className="flex items-center gap-2 rounded-2xl border border-cream-300 bg-white p-1">
            <button
              type="button"
              onClick={() => setQuantity((q) => Math.max(1, q - 1))}
              className="flex h-10 w-10 items-center justify-center rounded-xl text-espresso-800 transition hover:bg-cream-100"
              aria-label="Giảm số lượng"
            >
              <Minus className="h-4 w-4" />
            </button>
            <span className="w-8 text-center text-base font-bold text-espresso-950 tabular-nums">
              {quantity}
            </span>
            <button
              type="button"
              onClick={() => setQuantity((q) => q + 1)}
              className="flex h-10 w-10 items-center justify-center rounded-xl text-espresso-800 transition hover:bg-cream-100"
              aria-label="Tăng số lượng"
            >
              <Plus className="h-4 w-4" />
            </button>
          </div>

          <button
            type="button"
            onClick={handleConfirm}
            className="flex-1 rounded-2xl bg-roast-600 px-5 py-3.5 text-sm font-bold text-white shadow-md shadow-roast-900/15 transition hover:bg-roast-700"
          >
            Thêm vào đơn · <span className="tabular-nums">{formatVnd(lineTotal)}</span>
          </button>
        </div>
      </div>
    </div>
  );
}
