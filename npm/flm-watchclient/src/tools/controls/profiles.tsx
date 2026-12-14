// The options of a selector of the build type, which the status bar and the Export tab
// share: the build types that the server reports, in their groups (`profileGroups`), each
// group after a separator but the first.

import { profileGroups } from '../state/build';
import { preview } from '../state/store';

/** The mark after the name of the default build type in the selector of the status bar. */
export const DEFAULT_MARK = '★';

/**
 * The options of a selector on the build type `profile`: an empty option while `profile` is
 * `null`, then the build types in their groups, `profile` among them; the name `marked`, when
 * given, followed by `DEFAULT_MARK`. A browser that draws no separator in a selector leaves
 * the separators out.
 */
export function ProfileOptions({ profile, marked = null }: { profile: string | null; marked?: string | null }) {
  const groups = profileGroups(preview.value, profile).filter((group) => group.length > 0);
  return (
    <>
      {profile === null && <option value="" disabled />}
      {groups.map((group, index) => [
        index > 0 && <hr key={`before-${group[0]}`} />,
        ...group.map((name) => (
          <option key={name} value={name}>
            {name === marked ? `${name} ${DEFAULT_MARK}` : name}
          </option>
        )),
      ])}
    </>
  );
}
