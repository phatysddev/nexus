import { Card, PolicyBadge } from "../../../components/ui";

export function PrivacyView() {
  return (
    <Card>
      <h2 className="text-sm font-medium text-primary">
        Governed Autonomy Policies
      </h2>
      <p className="mt-1 text-[13px] text-secondary">
        Every tool or external action resolves to one of three explicit
        tiers.
      </p>
      <div className="mt-4 flex flex-wrap gap-2">
        <PolicyBadge policy="allowed" />
        <PolicyBadge policy="ask" />
        <PolicyBadge policy="denied" />
      </div>
    </Card>
  );
}
