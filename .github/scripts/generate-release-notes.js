const fs = require('fs');

function parseVersion(tag) {
  const match = tag.match(/^v?(\d+)\.(\d+)\.(\d+)(?:-(.+))?$/);
  if (!match) return null;
  
  return {
    major: parseInt(match[1]),
    minor: parseInt(match[2]),
    patch: parseInt(match[3]),
    prerelease: match[4] || null,
    original: tag
  };
}

/**
 * Compare two parsed version objects for sorting (newest first)
 * @param {Object} a - First version object
 * @param {Object} b - Second version object
 * @returns {number} - Comparison result
 */
function compareVersions(a, b) {
  if (a.major !== b.major) return b.major - a.major;
  if (a.minor !== b.minor) return b.minor - a.minor;
  if (a.patch !== b.patch) return b.patch - a.patch;
  
  if (a.prerelease && !b.prerelease) return 1; // stable > prerelease
  if (!a.prerelease && b.prerelease) return -1; // stable > prerelease
  if (a.prerelease && b.prerelease) {
    return b.prerelease.localeCompare(a.prerelease);
  }
  return 0;
}

function findPreviousTag(tags, currentTag, isPrerelease) {
  console.log('Current tag:', currentTag, 'Is prerelease:', isPrerelease);
  console.log('Available tags:', tags.map(t => t.name).slice(0, 10));
  
  const validTags = tags
    .map(tag => parseVersion(tag.name))
    .filter(parsed => parsed !== null)
    .sort(compareVersions);
  
  console.log('Parsed and sorted tags:', validTags.map(v => v.original).slice(0, 10));
  
  const currentIndex = validTags.findIndex(v => v.original === currentTag);
  if (currentIndex === -1) {
    console.log('Current tag not found in parsed tags, using original tag list approach');
    const tagIndex = tags.findIndex(tag => tag.name === currentTag);
    if (tagIndex > 0) {
      const fallbackTag = tags[tagIndex + 1].name;
      console.log('Fallback: using immediate previous tag:', fallbackTag);
      return fallbackTag;
    }
    return '';
  }
  if (isPrerelease) {
    console.log('Processing prerelease - looking for previous prerelease or last stable');
    
    const currentVersion = parseVersion(currentTag);
    if (!currentVersion) {
      console.log('Could not parse current tag, using fallback');
      return '';
    }
    
    const previousPrerelease = validTags
      .slice(currentIndex + 1)
      .find(v => 
        v.prerelease !== null && 
        v.major === currentVersion.major && 
        v.minor === currentVersion.minor && 
        v.patch === currentVersion.patch
      );
    
    if (previousPrerelease) {
      console.log('Found previous prerelease in same version:', previousPrerelease.original);
      return previousPrerelease.original;
    }
    
    const lastStable = validTags
      .slice(currentIndex + 1)
      .find(v => v.prerelease === null);
    
    if (lastStable) {
      console.log('No previous prerelease in same version, using last stable:', lastStable.original);
      return lastStable.original;
    }
    
    console.log('No previous releases found, showing all changes');
    return '';
  } else {
    console.log('Processing stable release - looking for previous stable release');
    const previousStable = validTags
      .slice(currentIndex + 1)
      .find(v => v.prerelease === null);
    
    if (previousStable) {
      console.log('Found previous stable release:', previousStable.original);
      return previousStable.original;
    }
    
    console.log('No previous stable release found, showing all changes');
    return '';
  }
}

async function generateReleaseNotes(github, context) {
  try {
    const { data: release } = await github.rest.repos.getRelease({
      owner: context.repo.owner,
      repo: context.repo.repo,
      release_id: context.payload.release.id
    });

    const currentTag = release.tag_name;
    const isPrerelease = release.prerelease;

    let template = '';
    try {
      template = fs.readFileSync('.github/release-notes-template.md', 'utf8');
      console.log('Successfully loaded release notes template');
    } catch (error) {
      console.log('Could not read release notes template:', error.message);
      template = '# Release Notes\n\n<!-- CHANGELOG_INSERTION_POINT -->\n\n## Downloads\n\nTemplate not found.';
    }

    let previousTag = '';
    try {
      const { data: tags } = await github.rest.repos.listTags({
        owner: context.repo.owner,
        repo: context.repo.repo,
        per_page: 100
      });

      previousTag = findPreviousTag(tags, currentTag, isPrerelease);
    } catch (error) {
      console.log('Could not get previous tag:', error.message);
    }

    let releaseNotesParams = {
      owner: context.repo.owner,
      repo: context.repo.repo,
      tag_name: currentTag,
      target_commitish: release.target_commitish || 'main'
    };

    if (previousTag) {
      releaseNotesParams.previous_tag_name = previousTag;
      console.log('Changelog range:', previousTag, '->', currentTag);
    } else {
      console.log('Generating changelog from beginning of history');
    }

    let githubNotes = '';
    try {
      const { data: generatedNotes } = await github.rest.repos.generateReleaseNotes(releaseNotesParams);
      githubNotes = generatedNotes.body;
      console.log('Successfully generated GitHub changelog');
    } catch (error) {
      console.log('Could not generate GitHub release notes:', error.message);
      githubNotes = '## What\'s Changed\n\nChangelog generation failed. Please try again later.';
    }

    let releaseBody = template;
    if (release.prerelease) {
      releaseBody = releaseBody.replace(/<!-- RELEASE_INCLUDE_START -->[\s\S]*?<!-- RELEASE_INCLUDE_END -->\s*/g, '');
      releaseBody = releaseBody.replace(/<!-- BETA_INCLUDE_START -->\s*/g, '');
      releaseBody = releaseBody.replace(/\s*<!-- BETA_INCLUDE_END -->/g, '');
      console.log('Beta release detected - processed include tags for beta release');
    } else {
      releaseBody = releaseBody.replace(/<!-- BETA_INCLUDE_START -->[\s\S]*?<!-- BETA_INCLUDE_END -->\s*/g, '');
      releaseBody = releaseBody.replace(/<!-- RELEASE_INCLUDE_START -->\s*/g, '');
      releaseBody = releaseBody.replace(/\s*<!-- RELEASE_INCLUDE_END -->/g, '');
      console.log('Stable release detected - processed include tags for stable release');
    }

    releaseBody = releaseBody.replace(/\{VERSION\}/g, release.tag_name);
    releaseBody = releaseBody.replace(/\\{VERSION\\}/g, release.tag_name);

    const insertionPoint = '<!-- CHANGELOG_INSERTION_POINT -->';
    const insertionIndex = releaseBody.indexOf(insertionPoint);
    if (insertionIndex !== -1) {
      releaseBody = releaseBody.slice(0, insertionIndex) + 
                  githubNotes + '\n\n' +
                  releaseBody.slice(insertionIndex + insertionPoint.length);
      console.log('Changelog inserted at designated insertion point');
    } else {
      const downloadsSectionIndex = releaseBody.indexOf('## Downloads');
      if (downloadsSectionIndex !== -1) {
        releaseBody = releaseBody.slice(0, downloadsSectionIndex) + 
                    githubNotes + '\n\n' +
                    releaseBody.slice(downloadsSectionIndex);
        console.log('Changelog inserted before Downloads section (fallback)');
      } else {
        releaseBody = releaseBody + '\n\n' + githubNotes;
        console.log('Changelog appended to end (no insertion point found)');
      }
    }

    console.log('Final release body length:', releaseBody.length);

    await github.rest.repos.updateRelease({
      owner: context.repo.owner,
      repo: context.repo.repo,
      release_id: context.payload.release.id,
      body: releaseBody
    });

    console.log('Release notes updated successfully!');
  } catch (error) {
    console.error('Error generating release notes:', error);
    throw error;
  }
}

module.exports = { generateReleaseNotes, parseVersion, compareVersions, findPreviousTag };
