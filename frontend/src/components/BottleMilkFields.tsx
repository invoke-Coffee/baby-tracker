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
          <Volume label="Breast milk" ml={value.breast} unit={unit} onChange={(breast) => set({ breast })} />
          <Volume label="Formula" ml={value.formula} unit={unit} onChange={(formula) => set({ formula })} />
          <p className="muted small">Prepared in all: {volume((value.breast ?? 0) + (value.formula ?? 0), unit)}</p>
        </>
      ) : (
        <>
          {presets.length > 0 && (
            <fieldset className="chips" aria-label="Recent amounts">
              {presets.map((p) => (
                <label key={p} className={value.amount === p ? 'chip on' : 'chip'}>
                  <input type="radio" name={`${name}-preset`} checked={value.amount === p} onChange={() => set({ amount: p })} />
                  {volume(p, unit)}
                </label>
              ))}
            </fieldset>
          )}
          <Volume label="Amount prepared" ml={value.amount} unit={unit} onChange={(amount) => set({ amount })} required />
        </>
      )}
    </>
  )
}
