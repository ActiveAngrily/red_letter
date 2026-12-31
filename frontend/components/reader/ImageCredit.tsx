const licenceUrl = 'https://www.nationalarchives.gov.uk/doc/open-government-licence/version/3/';
const licenceName = 'Open Government Licence v3.0';
const licenceNotice = 'Contains public sector information licensed under the ';

export function ImageCredit({ credit }: { credit: string }) {
  const notice = licenceNotice + licenceName + ' (' + licenceUrl + ').';
  if (!credit.endsWith(notice)) {
    const cc = /\((https:\/\/creativecommons\.org\/licenses\/[a-z-]+\/[0-9.]+\/)\)/i.exec(credit);
    if (cc) {
      return (
        <>
          {credit.slice(0, cc.index)}(<a href={cc[1]}>licence</a>){credit.slice(cc.index + cc[0].length)}
        </>
      );
    }
    return <>{credit}</>;
  }

  return (
    <>
      {credit.slice(0, -notice.length)}
      {licenceNotice}
      <a href={licenceUrl}>{licenceName}</a>.
    </>
  );
}
