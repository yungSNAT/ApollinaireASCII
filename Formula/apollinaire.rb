class Apollinaire < Formula
  desc "Static art, block lettering and animation as real ASCII text"
  homepage "https://yungsnat.github.io/ApollinaireASCII/"
  version "0.6.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.6.0/apollinaire-v0.6.0-aarch64-apple-darwin.tar.gz"
      sha256 "5d17aebaf3397743446e8091007293e2d960c9797c93a5eec9bbea9ef27919dd"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.6.0/apollinaire-v0.6.0-x86_64-apple-darwin.tar.gz"
      sha256 "237d4df3bbf01321254f768e8afbcee9835dbc074a09cbdeddc7a62fbb723705"
    end
  end
  on_linux do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.6.0/apollinaire-v0.6.0-aarch64-unknown-linux-musl.tar.gz"
      sha256 "b8a9bda2d28196702ca6217a71034d9ae963af381db4faa950dace7364c7f51f"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.6.0/apollinaire-v0.6.0-x86_64-unknown-linux-musl.tar.gz"
      sha256 "88da7a085dd1e1aaadb542f33557d7f3f8d5b104dce97fa9621da42dcfe1b1b6"
    end
  end

  def install
    bin.install "apollinaire"
    man1.install "man/apollinaire.1"
    bash_completion.install "completions/apollinaire.bash" => "apollinaire"
    zsh_completion.install "completions/_apollinaire"
    fish_completion.install "completions/apollinaire.fish"
    doc.install "README.md", "THIRD_PARTY_NOTICES.md", "DEPENDENCY_NOTICES.txt", "LICENSES"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/apollinaire --version")
  end
end
