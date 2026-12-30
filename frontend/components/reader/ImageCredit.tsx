const licenceUrl = 'https://www.nationalarchives.gov.uk/doc/open-government-licence/version/3/';
const licenceName = 'Open Government Licence v3.0';
const licenceNotice = 'Contains public sector information licensed under the ';

export function ImageCredit({ credit }: { credit: string }) {
  const notice = licenceNotice + licenceName + ' (' + licenceUrl + ').';
  if (!credit.endsWith(notice)) return <>{credit}</>;

  return (
    <>
      {credit.slice(0, -notice.length)}
      {licenceNotice}
      <a href={licenceUrl}>{licenceName}</a>.
    </>
  );
}
