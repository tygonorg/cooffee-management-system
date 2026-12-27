import { useEffect, useMemo, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { AlertTriangle, FlaskConical, Loader2, Plus, Trash2, X } from 'lucide-react';
import { api } from '../api/client';
import type { Ingredient } from '../types';
import { formatQty, formatVnd, formatWac } from '../utils/format';

interface DraftLine {
  ingredient_id: string;
  quantity_required: string;
  notes: string;
}

interface RecipeBomModalProps {
  productId: string | null;
  productName?: string;
  onClose: () => void;
  onSaved?: () => void;
}

export function RecipeBomModal({
  productId,
  productName,
  onClose,
  onSaved,
}: RecipeBomModalProps) {
  const queryClient = useQueryClient();
  const [selectedVariantId, setSelectedVariantId] = useState<string>('default');
  const [draftLines, setDraftLines] = useState<DraftLine[]>([]);
  const [feedback, setFeedback] = useState<{ kind: 'success' | 'error'; text: string } | null>(
    null,
  );

  const { data: recipeData, isLoading: loadingRecipe } = useQuery({
    queryKey: ['product-recipes', productId],
    queryFn: () => api.getProductRecipes(productId!),
    enabled: Boolean(productId),
  });

  const { data: ingredients = [] } = useQuery({
    queryKey: ['ingredients', 'active-bom'],
    queryFn: () => api.listIngredients({ include_inactive: true }),
    enabled: Boolean(productId),
  });

  const ingMap = useMemo(() => {
    const map = new Map<string, Ingredient>();
    for (const ing of ingredients) map.set(ing.id, ing);
    return map;
  }, [ingredients]);

  const activeGroup = useMemo(() => {
    if (!recipeData) return null;
    if (selectedVariantId === 'default') return recipeData.default_recipe;
    return (
      recipeData.variant_recipes.find((g) => g.variant_id === selectedVariantId) ??
      recipeData.default_recipe
    );
  }, [recipeData, selectedVariantId]);

  useEffect(() => {
    if (!recipeData) return;
    const grp =
      selectedVariantId === 'default'
        ? recipeData.default_recipe
        : recipeData.variant_recipes.find((g) => g.variant_id === selectedVariantId);
    if (!grp) return;
    setDraftLines(
      grp.lines.map((l) => ({
        ingredient_id: l.ingredient_id,
        quantity_required: String(l.quantity_required),
        notes: l.notes,
      })),
    );
  }, [recipeData, selectedVariantId]);

  useEffect(() => {
    setSelectedVariantId('default');
    setFeedback(null);
  }, [productId]);

  const saveMutation = useMutation({
    mutationFn: async () => {
      if (!productId) throw new Error('Thiếu mã món');
      const cleaned = draftLines
        .filter((l) => l.ingredient_id && Number(l.quantity_required) > 0)
        .map((l) => ({
          ingredient_id: l.ingredient_id,
          quantity_required: Number(l.quantity_required),
          notes: l.notes.trim(),
        }));
      return api.updateProductRecipes(productId, {
        variant_id: selectedVariantId === 'default' ? null : selectedVariantId,
        lines: cleaned,
      });
    },
    onSuccess: (updated) => {
      queryClient.setQueryData(['product-recipes', productId], updated);
      void queryClient.invalidateQueries({ queryKey: ['recipes-cost-analysis'] });
      setFeedback({
        kind: 'success',
        text: 'Đã lưu công thức định mức (BOM) và cập nhật giá vốn thành công.',
      });
      onSaved?.();
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Lưu công thức thất bại.',
      });
    },
  });

  if (!productId) return null;

  const sellingPrice = activeGroup?.selling_price ?? recipeData?.base_price ?? 0;
  const threshold = recipeData?.threshold_percent ?? 35;

  const liveCogsRaw = draftLines.reduce((acc, line) => {
    const ing = ingMap.get(line.ingredient_id);
    const qty = Number(line.quantity_required);
    if (!ing || !Number.isFinite(qty) || qty <= 0) return acc;
    return acc + qty * ing.weighted_avg_cost;
  }, 0);
  const liveCogs = Math.round(liveCogsRaw);
  const liveGrossProfit = sellingPrice - liveCogs;
  const liveFoodCostPct =
    sellingPrice > 0 ? Math.round((liveCogs / sellingPrice) * 1000) / 10 : 0;
  const liveHighWarning = sellingPrice > 0 && liveFoodCostPct > threshold;

  const addLine = () => {
    const usedIds = new Set(draftLines.map((l) => l.ingredient_id));
    const nextIng = ingredients.find((i) => i.is_active && !usedIds.has(i.id)) ?? ingredients[0];
    if (!nextIng) return;
    setDraftLines((prev) => [
      ...prev,
      { ingredient_id: nextIng.id, quantity_required: '10', notes: '' },
    ]);
  };

  return (
    <div className="fixed inset-0 z-[60] flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs">
      <div className="flex max-h-[90vh] w-full max-w-3xl flex-col overflow-hidden rounded-3xl bg-white shadow-2xl">
        {/* Header */}
        <div className="flex items-start justify-between border-b border-cream-200 px-6 py-4">
          <div className="flex items-center gap-3">
            <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-roast-100 text-roast-700">
              <FlaskConical className="h-5 w-5" />
            </div>
            <div>
              <h3 className="text-lg font-bold text-espresso-950">
                Công thức định mức (BOM): {recipeData?.product_name ?? productName}
              </h3>
              <p className="text-xs text-espresso-500">
                {recipeData ? `${recipeData.product_sku} · ${recipeData.category_name}` : 'Đang tải…'} · Tự động trừ kho &amp; lưu Snapshot giá vốn khi bán POS
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1.5 text-espresso-500 hover:bg-cream-100"
          >
            <X className="h-5 w-5" />
          </button>
        </div>

        {/* Body */}
        <div className="flex-1 space-y-5 overflow-y-auto px-6 py-5">
          {loadingRecipe || !recipeData ? (
            <div className="flex items-center justify-center py-12 text-sm text-espresso-500">
              <Loader2 className="mr-2 h-4 w-4 animate-spin text-roast-600" />
              Đang tải công thức…
            </div>
          ) : (
            <>
              {feedback && (
                <div
                  className={`flex items-center justify-between rounded-2xl border px-4 py-2.5 text-xs font-semibold ${
                    feedback.kind === 'success'
                      ? 'border-emerald-200 bg-emerald-50 text-emerald-800'
                      : 'border-rose-200 bg-rose-50 text-rose-800'
                  }`}
                >
                  <span>{feedback.text}</span>
                  <button type="button" onClick={() => setFeedback(null)}>
                    <X className="h-3.5 w-3.5" />
                  </button>
                </div>
              )}

              {/* Variant Selector */}
              <div className="flex flex-wrap gap-2">
                <button
                  type="button"
                  onClick={() => {
                    setFeedback(null);
                    setSelectedVariantId('default');
                  }}
                  className={`rounded-xl px-3.5 py-2 text-xs font-bold transition ${
                    selectedVariantId === 'default'
                      ? 'bg-espresso-900 text-cream-50'
                      : 'bg-cream-100 text-espresso-700 hover:bg-cream-200'
                  }`}
                >
                  Mặc định ({formatVnd(recipeData.base_price)})
                </button>
                {recipeData.variant_recipes.map((vr) => (
                  <button
                    key={vr.variant_id}
                    type="button"
                    onClick={() => {
                      setFeedback(null);
                      setSelectedVariantId(vr.variant_id ?? 'default');
                    }}
                    className={`rounded-xl px-3.5 py-2 text-xs font-bold transition ${
                      selectedVariantId === vr.variant_id
                        ? 'bg-espresso-900 text-cream-50'
                        : 'bg-cream-100 text-espresso-700 hover:bg-cream-200'
                    }`}
                  >
                    {vr.variant_name} ({formatVnd(vr.selling_price)})
                    {vr.uses_fallback && (
                      <span className="ml-1.5 rounded bg-amber-100 px-1.5 py-0.5 text-[10px] font-semibold text-amber-800">
                        kế thừa
                      </span>
                    )}
                  </button>
                ))}
              </div>

              {selectedVariantId !== 'default' && activeGroup?.uses_fallback && (
                <p className="rounded-xl bg-amber-50 px-3.5 py-2 text-xs text-amber-800 ring-1 ring-amber-200">
                  Size này đang kế thừa công thức mặc định. Bấm <strong>Lưu công thức</strong> để tạo định mức riêng cho size này.
                </p>
              )}

              {/* Real-time COGS Summary Cards */}
              <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
                <div className="rounded-2xl border border-cream-200 bg-cream-50/70 p-3.5">
                  <p className="text-[11px] font-semibold text-espresso-500">Giá bán</p>
                  <p className="mt-1 text-base font-extrabold text-espresso-950 tabular-nums">
                    {formatVnd(sellingPrice)}
                  </p>
                </div>
                <div className="rounded-2xl border border-cream-200 bg-cream-50/70 p-3.5">
                  <p className="text-[11px] font-semibold text-espresso-500">Giá vốn định mức</p>
                  <p className="mt-1 text-base font-extrabold text-roast-700 tabular-nums">
                    {formatVnd(liveCogs)}
                  </p>
                </div>
                <div className="rounded-2xl border border-cream-200 bg-cream-50/70 p-3.5">
                  <p className="text-[11px] font-semibold text-espresso-500">Lợi nhuận gộp</p>
                  <p
                    className={`mt-1 text-base font-extrabold tabular-nums ${
                      liveGrossProfit >= 0 ? 'text-emerald-700' : 'text-rose-700'
                    }`}
                  >
                    {formatVnd(liveGrossProfit)}
                  </p>
                </div>
                <div
                  className={`rounded-2xl border p-3.5 ${
                    liveHighWarning
                      ? 'border-rose-300 bg-rose-50'
                      : 'border-emerald-200 bg-emerald-50/70'
                  }`}
                >
                  <p className="text-[11px] font-semibold text-espresso-600">
                    % Giá vốn (Food Cost)
                  </p>
                  <div className="mt-1 flex items-center gap-1.5">
                    <span
                      className={`text-base font-extrabold tabular-nums ${
                        liveHighWarning ? 'text-rose-700' : 'text-emerald-800'
                      }`}
                    >
                      {liveFoodCostPct.toFixed(1)}%
                    </span>
                    {liveHighWarning && (
                      <span className="inline-flex items-center gap-0.5 rounded-full bg-rose-600 px-2 py-0.5 text-[10px] font-bold text-white">
                        <AlertTriangle className="h-2.5 w-2.5" /> &gt;{threshold}%
                      </span>
                    )}
                  </div>
                </div>
              </div>

              {/* Recipe Lines Table */}
              <div className="space-y-2.5">
                <div className="flex items-center justify-between">
                  <h4 className="text-xs font-bold tracking-wider text-espresso-700 uppercase">
                    Thành phần nguyên liệu ({draftLines.length})
                  </h4>
                  <button
                    type="button"
                    onClick={addLine}
                    className="inline-flex items-center gap-1 rounded-xl bg-cream-100 px-3 py-1.5 text-xs font-bold text-espresso-800 hover:bg-cream-200"
                  >
                    <Plus className="h-3.5 w-3.5" />
                    Thêm nguyên liệu
                  </button>
                </div>

                {draftLines.length === 0 ? (
                  <div className="rounded-2xl border border-dashed border-cream-300 bg-cream-50/40 px-4 py-8 text-center text-xs text-espresso-500">
                    Chưa có nguyên liệu nào. Món chưa có công thức sẽ lưu giá vốn tạm tính 0₫ khi bán.
                  </div>
                ) : (
                  <div className="space-y-2">
                    {draftLines.map((line, idx) => {
                      const ing = ingMap.get(line.ingredient_id);
                      const qty = Number(line.quantity_required) || 0;
                      const lineCost = ing ? Math.round(qty * ing.weighted_avg_cost) : 0;
                      return (
                        <div
                          key={`${line.ingredient_id}-${idx}`}
                          className="grid grid-cols-12 items-center gap-2 rounded-2xl border border-cream-200 bg-cream-50/40 p-2.5"
                        >
                          <div className="col-span-12 sm:col-span-5">
                            <select
                              value={line.ingredient_id}
                              onChange={(e) =>
                                setDraftLines((prev) =>
                                  prev.map((item, i) =>
                                    i === idx ? { ...item, ingredient_id: e.target.value } : item,
                                  ),
                                )
                              }
                              className="w-full rounded-xl border border-cream-300 bg-white px-2.5 py-2 text-xs font-semibold text-espresso-900 outline-none focus:border-roast-500"
                            >
                              {ingredients.map((i) => (
                                <option key={i.id} value={i.id}>
                                  {i.sku} — {i.name} ({formatWac(i.weighted_avg_cost)}₫/{i.base_unit})
                                </option>
                              ))}
                            </select>
                            {ing && (
                              <p className="mt-0.5 px-1 text-[10px] text-espresso-500">
                                Tồn: {formatQty(ing.current_stock)} {ing.base_unit}
                              </p>
                            )}
                          </div>
                          <div className="col-span-5 sm:col-span-3">
                            <div className="flex items-center gap-1">
                              <input
                                type="number"
                                step="any"
                                min="0.001"
                                value={line.quantity_required}
                                onChange={(e) =>
                                  setDraftLines((prev) =>
                                    prev.map((item, i) =>
                                      i === idx
                                        ? { ...item, quantity_required: e.target.value }
                                        : item,
                                    ),
                                  )
                                }
                                className="w-full rounded-xl border border-cream-300 bg-white px-2.5 py-2 text-right text-xs font-bold tabular-nums outline-none focus:border-roast-500"
                              />
                              <span className="shrink-0 text-xs font-semibold text-espresso-600">
                                {ing?.base_unit ?? ''}
                              </span>
                            </div>
                          </div>
                          <div className="col-span-5 text-right sm:col-span-3">
                            <p className="text-xs font-extrabold text-roast-700 tabular-nums">
                              {formatVnd(lineCost)}
                            </p>
                            <p className="text-[10px] text-espresso-400">
                              {ing ? `${formatWac(ing.weighted_avg_cost)}₫/${ing.base_unit}` : ''}
                            </p>
                          </div>
                          <div className="col-span-2 flex justify-end sm:col-span-1">
                            <button
                              type="button"
                              onClick={() =>
                                setDraftLines((prev) => prev.filter((_, i) => i !== idx))
                              }
                              className="rounded-lg p-1.5 text-rose-500 hover:bg-rose-50"
                              title="Xóa dòng"
                            >
                              <Trash2 className="h-4 w-4" />
                            </button>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>
            </>
          )}
        </div>

        {/* Footer */}
        <div className="flex items-center justify-between border-t border-cream-200 px-6 py-4">
          <p className="text-[11px] text-espresso-500">
            Ngưỡng cảnh báo giá vốn cao: <strong>&gt; {threshold}%</strong> giá bán
          </p>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={onClose}
              className="rounded-xl border border-cream-300 px-4 py-2 text-xs font-bold text-espresso-700 hover:bg-cream-50"
            >
              Đóng
            </button>
            <button
              type="button"
              disabled={loadingRecipe || saveMutation.isPending}
              onClick={() => saveMutation.mutate()}
              className="inline-flex items-center gap-1.5 rounded-xl bg-roast-600 px-5 py-2 text-xs font-bold text-white hover:bg-roast-700 disabled:opacity-50"
            >
              {saveMutation.isPending && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
              Lưu công thức
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
