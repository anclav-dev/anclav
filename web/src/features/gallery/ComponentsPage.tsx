/* Development only: every shared primitive in its states, for design review
   (docs/DESIGN.md). Not part of the product; release builds leave it out. */
import { ButtonsSection, FieldsSection, SelectSection, SwitchSection } from './ControlsSections'
import { BadgesSection, LiveSection, LoadingSection, PanelSection, RowsSection } from './DisplaySections'
import {
  AlertsSection, ChipsSection, EmptyAndToastSection, FactsSection, PopupsSection, RailSection, TableSection,
} from './FeedbackSections'
import { ChecksSection, ChoicesSection, SettingsLayoutSection, TextareaSection } from './FormSections'
import { DialogSection, HeaderControlsSection, MenuSection } from './OverlaySections'

export function ComponentsPage() {
  return (
    <div className="flex flex-col gap-6">
      <header>
        <h1 className="text-2xl font-medium">Components</h1>
        <p className="mt-1 text-sm text-muted-foreground">The shared primitives in their states.</p>
      </header>
      <ButtonsSection />
      <FieldsSection />
      <TextareaSection />
      <SelectSection />
      <SwitchSection />
      <ChecksSection />
      <ChoicesSection />
      <BadgesSection />
      <LoadingSection />
      <RowsSection />
      <PanelSection />
      <LiveSection />
      <SettingsLayoutSection />
      <AlertsSection />
      <EmptyAndToastSection />
      <ChipsSection />
      <FactsSection />
      <TableSection />
      <DialogSection />
      <HeaderControlsSection />
      <MenuSection />
      <PopupsSection />
      <RailSection />
    </div>
  )
}
