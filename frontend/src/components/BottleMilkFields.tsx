import type { BottleMilk, Milk } from '../bottle'
import { volume, type VolumeUnit } from '../units'
import { Volume } from './Fields'

const LABELS: Record<Milk, string> = {
  breast_milk: 'Breast milk',
  formula: 'Formula',
  mixed: 'Both',
}

/** The milk in a bottle: one kind with an amount, or both with an amount of each. */
export function BottleMilkFields({ value, onChange, unit, name, presets = [] }: { value: BottleMilk; onChange: (v: BottleMilk) => void; unit: VolumeUnit; name: string; presets?: number[] }) {
  const set = (p: Partial<BottleMilk>) => onChange({ ...value, ...p })
  const mixed = value.milk === 'mixed'
  return (
    <>
      <fieldset className="chips" aria-label="Milk">
        {(['breast_milk', 'formula', 'mixed'] as const).map((m) => (
          <label key={m} className={value.milk === m ? 'chip on' : 'chip'}>
            <input
              type="radio"
              name={name}
              checked={value.milk === m}
              onChange={() =>
                // Splitting a single amount starts with it all as the milk it was.
                set(
                  m === 'mixed' && !mixed && value.breast == null && value.formula == null
                    ? {
                        milk: m,
                        breast: value.milk === 'breast_milk' ? value.amount : null,
                        formula: value.milk === 'formula' ? value.amount : null,
                      }
                    : { milk: m },
                )
              }
            />
            {LABELS[m]}
          </label>
        ))}
      </fieldset>
      {mixed ? (
        <>
          <Presets label="Recent breast milk amounts" name={`${name}-preset-breast`} presets={presets} value={value.breast} unit={unit} onPick={(breast) => set({ breast })} />
          <Volume label="Breast milk" ml={value.breast} unit={unit} onChange={(breast) => set({ breast })} />
          <Presets label="Recent formula amounts" name={`${name}-preset-formula`} presets={presets} value={value.formula} unit={unit} onPick={(formula) => set({ formula })} />
          <Volume label="Formula" ml={value.formula} unit={unit} onChange={(formula) => set({ formula })} />
          <p className="muted small">Prepared in all: {volume((value.breast ?? 0) + (value.formula ?? 0), unit)}</p>
        </>
      ) : (
        <>
          <Presets label="Recent amounts" name={`${name}-preset`} presets={presets} value={value.amount} unit={unit} onPick={(amount) => set({ amount })} />
          <Volume label="Amount prepared" ml={value.amount} unit={unit} onChange={(amount) => set({ amount })} required />
        </>
      )}
    </>
  )
}

/** Quick picks: the amounts of recent bottles. */
function Presets({ label, name, presets, value, unit, onPick }: { label: string; name: string; presets: number[]; value: number | null; unit: VolumeUnit; onPick: (ml: number) => void }) {
  if (!presets.length) return null
  return (
    <fieldset className="chips" aria-label={label}>
      {presets.map((p) => (
        <label key={p} className={value === p ? 'chip on' : 'chip'}>
          <input type="radio" name={name} checked={value === p} onChange={() => onPick(p)} />
          {volume(p, unit)}
        </label>
      ))}
    </fieldset>
  )
}
